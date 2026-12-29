"""Offline source and wire controls (#451). No product imports or provider."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
QUESTION = 'Is the fallback still 5 ms?\n'
INSTRUCTIONS = '''# Agent reviewer

Review only the change you are given. Do not edit files.

# Skill verify-claims

Check the fallback in the supplied file.'''
ANSWER = 'The default is still 5 ms.\n'  # Intentionally wrong on the change.


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def run(root, *args, status=0, data=None):
    env = dict(PATH=os.environ['PATH'], HOME=str(root.parent), LC_ALL='C',
               GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL=os.devnull,
               WRITFOLD_KB=str(root))
    result = subprocess.run(args, cwd=root, env=env, input=data, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, timeout=180)
    require(result.returncode == status, (args, result.returncode, result.stderr[:400]))
    return result.stdout


def git(root, *args):
    return run(root, 'git', '-c', 'user.name=Witness', '-c', 'user.email=fixture@example.invalid', *args)


def strict(raw):
    def unique(pairs):
        require(len(dict(pairs)) == len(pairs), 'duplicate key')
        return dict(pairs)
    return json.loads(raw.decode('utf-8'), object_pairs_hook=unique)


def prepare(root, core, changed):
    def kb(*args, status=0):
        return strict(run(root, core, 'kb', *args, '--json', status=status))

    git(root, 'init', '-q', '-b', 'main')
    kb('init', '--example', 'agent')
    defs = root / '.writfold'
    (defs / 'tools/git.diff.toml').unlink()
    profile = defs / 'agents/reviewer.toml'
    profile.write_text(profile.read_text().replace(', "git.diff"', '').replace(', "summarise"', ''))
    (defs / 'skills/verify-claims.toml').write_text('''schema = "writfold-skill/1"
id = "verify-claims"
tools = ["repo.read"]
plan = "claims-review"
instructions = "Check the fallback in the supplied file."
''')
    (root / 'config').write_bytes(b'fallback=5\nold\n')
    (root / 'peer').write_bytes(b'fallback=51\nother\n')
    (root / 'empty').touch()
    git(root, 'add', '.')
    git(root, 'commit', '-qm', 'base')
    (root / 'config').write_bytes(b'fallback=' + (b'50' if changed else b'5') + b'\nSYNTHETIC_PRIVATE\n')
    git(root, 'commit', '-qam', 'candidate')
    rev = git(root, 'rev-parse', 'HEAD').decode().strip()
    run_id = kb('checkpoint', '--new-run', '--project', 'harbor', '--task', 'Review fallback',
                '--note', 'Started')['rows'][0]['id']
    scope = ('--run', run_id, '--repo', root)
    kb('plan', 'set', 'claims-review', *scope)
    pkg, task = root.parent / 'pkg', root.parent / 'task'
    task.write_text(QUESTION)
    admission = kb('agent', 'prepare', 'reviewer', '--input', task, '--out', pkg, *scope)
    inv = admission['invocation']
    month = f'{run_id[4:8]}-{run_id[8:10]}'
    recorded = root / 'runs' / month / run_id / 'invocations' / (inv + '.json')
    require(recorded.read_bytes() == (pkg / 'invocation.json').read_bytes(), 'record substitution')
    record = strict(recorded.read_bytes())
    require((record['run'], record['step'], record['agent'], record['id']) ==
            (run_id, 'claims-review#1/review', 'reviewer', inv), 'wrong invocation')
    require([d['id'] for d in record['definitions'] if d['kind'] == 'tool'] == ['repo.read'], 'grant')
    digest = hashlib.sha256()
    for name, expected in [('instructions.md', INSTRUCTIONS), ('input', QUESTION)]:
        content = (pkg / name).read_bytes()
        require(content == expected.encode(), name)
        digest.update(name.encode() + len(content).to_bytes(8, 'big') + content)
    require(record['package'] == 'sha256:' + digest.hexdigest(), 'package digest')
    # A tool that consults the live checkout instead of the commit must fail.
    (root / 'config').write_bytes(b'fallback=99\n')
    return rev, run_id, inv, pkg


def source(root, rev, changed, paths):
    # Literal inventory, independent of the files built above and of the sender.
    gold = {'config': (b'fallback=50\nSYNTHETIC_PRIVATE\n', 12) if changed else
                      (b'fallback=5\nSYNTHETIC_PRIVATE\n', 11),
            'peer': (b'fallback=51\nother\n', 12), 'empty': (b'', 0)}
    entries = git(root, 'ls-tree', '-z', rev).split(b'\0')
    tree = {path: meta for row in entries if row for meta, path in [row.split(b'\t')]}
    expected = []
    for index, path in enumerate(paths, 1):
        row = dict(id=f'c{index}', path=path, commit=rev)
        if path == 'missing':
            require(b'missing' not in tree, 'fixture unexpectedly exists')
            expected.append(dict(row, error='absent'))
            continue
        raw, end = gold[path]
        blob = run(root, 'git', 'hash-object', '--stdin', data=raw).decode().strip()
        require(tree[path.encode()] == f'100644 blob {blob}'.encode(), 'fixture tree')
        require(git(root, 'show', f'{rev}:{path}') == raw, 'fixture blob')
        expected.append(dict(row, mode='100644', blob=blob, length=len(raw),
                             sha256=hashlib.sha256(raw).hexdigest(), text=raw[:end].decode(),
                             range=[0, end], omitted=[end, len(raw)] if raw else None))
    return expected


def raw_source(root, changed, path, capture):
    # No identity from the captured result selects the expected tree or file.
    rev = git(root, 'rev-parse', 'refs/tags/subject').decode().strip()
    row, = source(root, rev, changed, [path])
    if path == 'missing':
        expected = b'absent'
    else:
        metadata = [rev, path, row['mode'], row['blob'], row['sha256']]
        expected = b'\0'.join([s.encode() for s in metadata] + [git(root, 'show', f'{rev}:{path}')])
    if capture != expected:
        print('source mismatch')
        return 2
    return 0


def receiver(raw, inv, changed, paths):
    # Do not use the adapter's return value or its log as the expected request.
    if not raw:
        return 'missing frame'
    if raw.count(b'\n') != 1 or not raw.endswith(b'\n'):
        return 'framing'
    try:
        frame = strict(raw)
    except ValueError as exc:
        return str(exc)
    if b'SYNTHETIC_PRIVATE' in raw:
        return 'leak'
    results = {'config': ('fallback=50\n' if changed else 'fallback=5\n', 'line limit'),
               'peer': ('fallback=51\n', 'line limit'), 'empty': ('', 'complete'),
               'missing': (None, 'absent')}
    calls, replies = [], []
    for n, path in enumerate(paths, 1):
        calls.append(dict(id=f'c{n}', tool='repo.read', path=path, lines=1))
        text, status = results[path]
        replies.append(dict(role='tool', id=f'c{n}', content=text, status=status))
    expected = dict(invocation=inv, messages=[dict(role='system', content=INSTRUCTIONS),
                    dict(role='user', content=QUESTION), dict(role='assistant', calls=calls), *replies])
    return 'ok' if equal(frame, expected) else 'request'


def equal(left, right):
    # Distinguish JSON true from 1, and 1.0 from 1.
    return json.dumps(left, sort_keys=True) == json.dumps(right, sort_keys=True)


def exercise(root, pkg, rev, inv, changed, fault, paths, expected):
    gold = source(root, rev, changed, paths)
    calls = [dict(id=f'c{n}', tool='repo.read', path=p, lines=1) for n, p in enumerate(paths, 1)]
    capture = root.parent / ('capture-' + fault + '-' + paths[0] + str(len(paths)))
    require(not capture.exists(), 'stale capture')
    raw = run(root, 'perl', HERE / 'sender.pl', pkg, rev, capture, fault,
              data=json.dumps(calls).encode() + b'\n')
    stage = 'no capture'
    if capture.exists():
        observed = strict(capture.read_bytes())
        stage = 'ok' if equal(observed, gold) else 'source'
    verdict = receiver(raw, inv, changed, paths)
    log = receiver(Path(str(capture) + '.log').read_bytes(), inv, changed, paths)
    require((stage, verdict, log) == expected, (fault, paths, stage, verdict, log, expected))
    print(f'{fault:12} {"+".join(paths):12} source={stage:10} wire={verdict:14} log={log}')


def deliver(root, core, run_id, inv):
    report = root.parent / 'wrong.md'
    report.write_text(ANSWER)
    created = strict(run(root, core, 'kb', 'deliver', 'prepare', '--mode', 'claims-report',
                         '--from', report, '--invocation', inv, '--run', run_id, '--json'))
    row = strict(run(root, core, 'kb', 'deliver', 'check', created['rows'][0]['id'],
                     '--run', run_id, '--json', status=2))['rows'][0]
    checks = {v['check']: v['status'] for v in row['more'] if v['label'] == 'check'}
    require('blocked' in row['flags'] and checks['invocation.bound'] == 'satisfied'
            and checks['report.read'] == 'open', 'binding is not correctness')
    print('wrong report bound; human review still open')


def matrix(core, changed):
    with tempfile.TemporaryDirectory(prefix='witness-') as temp:
        root = Path(temp) / 'harbor'
        root.mkdir()
        rev, run_id, inv, pkg = prepare(root, core, changed)
        def case(fault, path='config', expected=('ok', 'ok', 'ok')):
            exercise(root, pkg, rev, inv, changed, fault, path.split('+'), expected)
        case('clean')
        case('old', expected=('source', 'request' if changed else 'ok', 'request' if changed else 'ok'))
        if changed:
            case('clean', 'empty')
            case('clean', 'missing')
            case('clean', 'config+peer')
            case('no-capture', expected=('no capture', 'ok', 'ok'))
            for fault, error in [('digit', 'request'), ('marker', 'request'), ('role', 'request'),
                                 ('instruction', 'request'), ('duplicate', 'duplicate key'),
                                 ('extra', 'request'), ('frames', 'framing'), ('no-wire', 'missing frame'),
                                 ('leak', 'leak')]:
                case(fault, expected=('ok', error, 'ok'))
            case('swap', 'config+peer', ('ok', 'request', 'ok'))
            deliver(root, core, run_id, inv)


if __name__ == '__main__':
    if sys.argv[1] == '--raw-source':
        _, _, scenario, path = sys.argv
        require(scenario in ('5', '50'), 'scenario')
        sys.exit(raw_source(Path.cwd(), scenario == '50', path, sys.stdin.buffer.read()))
    binary = Path(sys.argv[1]).resolve(strict=True)
    for changed in (False, True):
        print('5 → 50' if changed else '5 → 5')
        matrix(binary, changed)
