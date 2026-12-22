"""Exercise the static Core install with and without the operator console (#450).

Run in the network-disabled unit service. No access to a live KB or provider.
"""
import argparse
import filecmp
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile

KIT = Path(__file__).resolve().parent
ROOT = KIT.parents[2]
FIXTURE = runpy.run_path(str(KIT / 'check.py'))
TARGET = 'x86_64-unknown-linux-musl'
CORE, AGENT = 'writfold', 'writfold-agent'


def require(value, reason):
    if not value:
        raise RuntimeError(reason)


def build(tree, names, flags):
    args = ['cargo', 'build', '--locked', '--offline', '--target', TARGET,
            '--message-format=json-render-diagnostics', *flags]
    for name in names:
        args.extend(['-p', name])
    output = subprocess.check_output(args, cwd=tree, timeout=900)
    features, bins = {}, {}
    for line in output.splitlines():
        item = json.loads(line)
        if item['reason'] != 'compiler-artifact':
            continue
        if item['executable']:
            bins[item['target']['name']] = Path(item['executable'])
        key = item['package_id'], item['target']['name']
        features.setdefault(key, set()).add(tuple(sorted(item['features'])))
    require(set(bins) == set(names), bins)
    for path in bins.values():
        headers = subprocess.check_output(['readelf', '-l', '-d', path], timeout=180)
        require(b'INTERP' not in headers and b'(NEEDED)' not in headers, path)
    return features, bins


def changed(core, both):
    return [key for key, flags in core.items() if both.get(key) != flags]


def planted(tmp, flags):
    # Adding a feature through the other binary can change the library that
    # Core actually links even when the package name allowlist is unchanged.
    tree = tmp / 'plant'
    tree.mkdir()
    for name in ['Cargo.lock', 'Cargo.toml']:
        shutil.copyfile(ROOT / name, tree / name)
    for name in ['apps', 'crates', 'tools']:
        shutil.copytree(ROOT / name, tree / name)
    (tree / 'fixtures').symlink_to(ROOT / 'fixtures', target_is_directory=True)
    with (tree / 'apps/writfold-agent/Cargo.toml').open('a') as manifest:
        manifest.write('\n[dependencies.serde_json]\nworkspace = true\nfeatures = ["unbounded_depth"]\n')
    # Cargo must update the local member's dependency list, not any version.
    lock = tree / 'Cargo.lock'
    before = lock.read_text()
    key = 'name = "writfold-agent"'
    start, rest = before.split(key)
    lock.write_text(start + key + rest.replace(' "ratatui",', ' "ratatui",\n "serde_json",', 1))
    core, _ = build(tree, [CORE], flags)
    both, _ = build(tree, [CORE, AGENT], flags)
    drift = changed(core, both)
    require(any(name == 'serde_json' and any('unbounded_depth' in fs for fs in both[key, name])
                for key, name in drift), ('missed feature plant', drift))
    print('caught transitive feature leak into Core: serde_json/unbounded_depth')
    with (tree / 'apps/writfold/src/main.rs').open('a') as main:
        main.write('\nuse writfold_agent as forbidden;\n')
    bad = subprocess.run(['cargo', 'build', '--locked', '--offline', '--target', TARGET,
                          '--message-format=json', '-p', CORE, *flags], cwd=tree,
                         stdout=subprocess.PIPE, timeout=900)
    messages = [json.loads(line) for line in bad.stdout.splitlines()]
    require(bad.returncode == 101 and any(
        item['reason'] == 'compiler-message' and item['target']['name'] == CORE
        and (item['message']['code'] or {}).get('code') == 'E0432'
        and 'writfold_agent' in item['message']['message'] for item in messages),
        'did not reject the illegal agent import at the intended boundary')
    print('caught illegal application import: rustc E0432')


def exercise(tmp, core, agent, tracer):
    root = tmp / 'kb'
    root.mkdir()
    install = tmp / 'bin'
    install.mkdir()
    binary = install / CORE
    console = install / AGENT
    shutil.copyfile(core, binary).chmod(0o755)
    env = {'HOME': str(tmp), 'PATH': f'{install}:/usr/bin:/bin', 'LC_ALL': 'C',
           'GIT_CONFIG_NOSYSTEM': '1', 'GIT_CONFIG_GLOBAL': os.devnull, 'WRITFOLD_KB': str(root)}
    _, run, _, _ = FIXTURE['prepare'](root, binary, True)

    trace = runpy.run_path(str(KIT / 'trace_core.py')) if tracer else None
    if trace:
        trace['calibrate'](tracer, root, env)

    def output(*args, data=None):
        if trace and args[0] == CORE:
            return trace['checked'](tracer, args, root, env, data)
        return subprocess.check_output(args, cwd=root, env=env, input=data, timeout=180)

    def inspect(present):
        require(bool(shutil.which(AGENT, path=env['PATH'])) == present, 'wrong install')
        require(output(CORE, '--version').startswith(b'writfold '), 'wrong Core startup')
        packet = output(CORE, 'kb', 'resume', run, '--packet')
        require(b'packet=complete' in packet and b'Started' in packet, packet)
        hook = output(CORE, 'kb', 'hook', 'session-start',
                      data=json.dumps({'session_id': 'fixture', 'cwd': str(root)}).encode())
        context = json.loads(hook)['hookSpecificOutput']['additionalContext']
        require(context.startswith('Writfold KB brief') and run in context, context)
        if present:
            seen = output(AGENT, '--kb', root, '--run', run, '--once')
            require(seen == packet, 'console did not show the Core handover')
        return packet, context

    output(CORE, 'kb', 'resume', run, '--packet')  # warm the disposable index
    expected = inspect(False)
    shutil.copyfile(agent, console).chmod(0o755)
    require(inspect(True) == expected, 'changed after agent install')
    console.unlink()
    require(inspect(False) == expected, 'changed after agent removal')
    print('Core alone → paired → alone: same packet and Claude Code session-start context')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--release', action='store_true')
    parser.add_argument('--plant', action='store_true')
    parser.add_argument('--trace', type=Path, help='absolute path of an external strace')
    args = parser.parse_args()
    profile = ['--release'] if args.release else []
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory)
        for flags in [profile, [*profile, '--all-features']]:
            core, solo = build(ROOT, [CORE], flags)
            alone = tmp / 'standalone'
            shutil.copyfile(solo[CORE], alone)
            build(ROOT, [AGENT], flags)
            both, bins = build(ROOT, [CORE, AGENT], flags)
            require(filecmp.cmp(alone, bins[CORE], shallow=False), 'different Core executable')
            require(not changed(core, both), changed(core, both))
            print('static musl, unchanged Core features:', flags or 'default', flush=True)
            case = tmp / ('all' if '--all-features' in flags else 'default')
            case.mkdir()
            exercise(case, alone, bins[AGENT], args.trace)
        if args.plant:
            planted(tmp, profile)
