"""TLC controls for the mediated read. Run inside the offline unit image."""
from pathlib import Path
import subprocess
import tempfile

SPEC = Path(__file__).resolve().parent
JAR = '/opt/tla/tla2tools.jar'


def check(directory, base, name, fault=None, target=None, module='NativeRead'):
    config = base
    if fault:
        config = base.replace('Fault = "None"', f'Fault = "{fault}"')
    if target and not fault:
        config = config.replace('INVARIANTS ', f'INVARIANTS {target} ')
    path = directory / f'{name}.cfg'
    path.write_text(config)
    result = subprocess.run(['java', '-XX:+UseParallelGC', '-Xmx256m', '-cp', JAR,
                             'tlc2.TLC', '-workers', '1', '-config', path.name,
                             module + '.tla'], cwd=directory, timeout=40,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    if not target:
        ok = result.returncode == 0 and 'Model checking completed. No error has been found.' in result.stdout
    elif target == 'SilentRecovery':
        ok = result.returncode != 0 and 'Action property SilentRecovery is violated.' in result.stdout
    else:
        ok = result.returncode == 12 and f'Invariant {target} is violated.' in result.stdout
    if not ok:
        raise RuntimeError(f'{name} ({result.returncode}): {result.stdout[-3000:]}')
    count = next(line for line in result.stdout.splitlines() if 'distinct states found' in line)
    print(name, target or 'clean', count, flush=True)


with tempfile.TemporaryDirectory() as tmp:
    directory = Path(tmp)
    (directory / 'NativeRead.tla').write_bytes((SPEC / 'NativeRead.tla').read_bytes())
    base = (SPEC / 'NativeRead.cfg').read_text()
    check(directory, base, 'baseline')
    for fault, target in [('SkipRecheck', 'Authority'), ('AcceptOther', 'OnlyMatching'),
                          ('LatePublish', 'CancelFences'), ('BeforeCommit', 'OnlyCommitted'),
                          ('DropGap', 'NoFalseNegative'), ('Replay', 'NoReplay')]:
        check(directory, base, 'mutant-' + fault, fault, target)
    for target in ['NoSuccess', 'NoLateResult', 'NoUncertainStart', 'NoUnstartedIntent']:
        check(directory, base, 'probe-' + target, target=target)

    module = 'NativePacket'
    (directory / 'NativePacket.tla').write_bytes((SPEC / 'NativePacket.tla').read_bytes())
    base = (SPEC / 'NativePacket.cfg').read_text()
    check(directory, base, 'packet', module=module)
    for fault, target in [('AcceptForeign', 'ExactReceipt'), ('IgnoreSource', 'ExactReceipt'),
                          ('Duplicate', 'FirstOnly'), ('Overwrite', 'FirstOnly'),
                          ('LoseLate', 'FirstOnly'), ('Partial', 'WholePacket'),
                          ('Swap', 'Ordered'), ('ErrorAsText', 'TextOnly'),
                          ('LastOnly', 'NoLatePublication'),
                          ('IgnoreConflict', 'ConflictFences'), ('ResumePublish', 'SilentRecovery')]:
        check(directory, base, 'mutant-' + fault, fault, target, module)
    for target in ['NoRecoveredPair', 'NoLatePair', 'NoIdempotentPair', 'NoFrozenPair']:
        check(directory, base, 'probe-' + target, target=target, module=module)
