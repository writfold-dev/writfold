# A record Git left unmerged is reported and none of its text is shown (#1719).
import os
import subprocess
import sys
import tempfile

BIN = sys.argv[1]
ROOT = tempfile.mkdtemp(prefix='writfold-unmerged-')
KB = f'{ROOT}/kb'
ENV = {'PATH': os.environ['PATH'], 'HOME': ROOT, 'WRITFOLD_KB': KB, 'WRITFOLD_SESSION': 's-one'}


def fail(why):
    print('unmerged: FAIL:', why)
    sys.exit(1)


def kb(want, *args):
    run = subprocess.run([BIN, 'kb', *args, '--kb', KB], cwd=KB, env=ENV, capture_output=True, text=True, timeout=60)
    said = run.stdout + run.stderr
    if want is not None and run.returncode != want:
        fail(f'{args} exit {run.returncode}, not {want}:\n{said}')
    return said


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)


os.makedirs(KB)
subprocess.run(['git', 'init', '-q', '-b', 'main'], cwd=KB, env=ENV, check=True)
kb(0, 'init')
write(f'{KB}/projects/demo/README.md', '# demo\n')
kb(0, 'checkpoint', '--new-run', '--project', 'demo', '--task', 'merge', '--note', 'first entry')
month = next(iter(os.listdir(f'{KB}/runs')))
run = next(iter(os.listdir(f'{KB}/runs/{month}')))
cp_dir = f'{KB}/runs/{month}/{run}/checkpoints'
cp_file = next(iter(sorted(os.listdir(cp_dir))))
path = f'{cp_dir}/{cp_file}'
clean = open(path).read()
body = '<<<<<<< HEAD\nours-text\n=======\ntheirs-text\n>>>>>>> origin/main\n'
write(path, clean + '\n## 2030-01-01T00:00:00Z\n\n' + body)

for args in (('resume', run), ('runs',), ('timeline', run), ('brief',)):
    said = kb(None, *args)
    for marker in ('ours-text', 'theirs-text', '<<<<<<<', '>>>>>>>'):
        if marker in said:
            fail(f'{args} shows {marker}:\n{said}')
    if args[0] != 'runs' and 'unmerged' not in said:
        fail(f'{args} does not name the file as unmerged:\n{said}')
    if args[0] == 'runs' and 'unreadable=' not in said:
        fail(f'runs does not count it:\n{said}')

said = kb(2, 'lint', '--records')
line = (clean + '\n## x\n\n').count('\n') + 1
if f'conflict markers at line {line}' not in said or f'{cp_file}:{line}' not in said:
    fail(f'lint does not report the line {line}:\n{said}')

# A record body with all three markers; an underline alone is a heading.
write(f'{KB}/projects/demo/underline.md', '# demo\n\nA heading\n=======\n')
write(path, clean)
if 'unmerged' in kb(0, 'lint', '--records'):
    fail('an underline alone is taken for a conflict')
if 'first entry' not in kb(0, 'resume', run):
    fail('the file does not read again')
write(f'{KB}/trackers/t/WR-1.md', f'---\nticket: WR-1\nstatus: open\n---\n{body}')
if 'WR-1.md' not in kb(2, 'lint', '--records'):
    fail('a marked record body is not reported')
print('unmerged: ok')
