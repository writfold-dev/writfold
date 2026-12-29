"""A write that was made is exit 0 whatever the index can say of it (#1720).

    python3 kb_made_write.py path/to/writfold

With the index's write lock held by another process each write verb exits 0,
names what it wrote and says the index is behind; a gate that does not pass
still exits 2; ten writers at once count no exit 2. Then two callers
without a session: a write into a run taken from a pointer says which
(#1718). Exits 1 on the first failure.
"""
import glob
import os
import re
import sqlite3
import subprocess
import sys
import tempfile
import threading

WRITFOLD = os.path.abspath(sys.argv[1])
ROOT = tempfile.mkdtemp(prefix='writfold-made-', dir=os.environ.get('TMPDIR'))
KB = os.path.join(ROOT, 'kb')
ENV = {'PATH': os.environ['PATH'], 'HOME': os.path.join(ROOT, 'home'), 'TMPDIR': ROOT,
       'GIT_CONFIG_GLOBAL': '/dev/null', 'GIT_AUTHOR_NAME': 't',
       'GIT_AUTHOR_EMAIL': 't@example.invalid', 'GIT_COMMITTER_NAME': 't',
       'GIT_COMMITTER_EMAIL': 't@example.invalid'}


def fail(what):
    print('FAIL:', what)
    sys.exit(1)


def put(path, text):
    full = os.path.join(KB, path)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    with open(full, 'w') as out:
        out.write(text)


def git(*args):
    subprocess.run(['git', *args], cwd=KB, env=ENV, check=True, capture_output=True)


def kb(*args, session='one'):
    env = dict(ENV, WRITFOLD_SESSION=session) if session else ENV
    ran = subprocess.run([WRITFOLD, 'kb', *args, '--kb', KB], cwd=KB,
                         env=env, capture_output=True, text=True)
    return ran.returncode, ran.stdout + ran.stderr


def made(expected, *args, session='one'):
    code, said = kb(*args, session=session)
    if code != expected:
        fail(f'{args}: exit {code}, not {expected}\n{said}')
    return said


os.makedirs(KB)
os.makedirs(ENV['HOME'])
git('init', '-q', '-b', 'main')
made(0, 'init')
# This KB commits nothing (#1724): its gates judge the KB itself, and a commit
# of another writer's while a command runs makes that run unknown.
os.remove(f'{KB}/.writfold/kb.toml')
for gate, command in (('passes', 'true'), ('breaks', 'false')):
    put(f'.writfold/gates/{gate}.toml',
        f'schema = "writfold-gate/1"\nid = "{gate}"\nversion = 1\nclass = "mechanical"\ntimeout_seconds = 30\n'
        f'scope = ["docs/**"]\nargv = ["{command}"]\naccept = ["satisfied"]\n')
put('.writfold/plans/work.toml',
    'schema = "writfold-plan/1"\nname = "work"\nsteps = ["one: passes", "two: breaks"]\n')
put('docs/a.md', 'a\n')
git('add', '-A')
git('commit', '-qm', 'policy')
made(0, 'checkpoint', '--new-run', '--project', 'demo', '--task', 't', '--note', 'start')
made(0, 'record', 'ticket', 'T-0', '--title', 'before')

# Another process holds the index, as a long refresh of another writer does.
held = [sqlite3.connect(path) for path in glob.glob(f'{KB}/.git/writfold/*.sqlite')]
if not held:
    fail('no index file to hold')
for conn in held:
    conn.execute('BEGIN IMMEDIATE')
for args in (('checkpoint', '--note', 'held'),
             ('record', 'ticket', 'T-1', '--title', 'one'),
             ('observe', '--source', 'web', '--locator', 'x', '--status', 'ok'),
             ('plan', 'set', 'work'),
             ('gate', 'run', 'passes'),
             ('plan', 'advance'),
             ('status', 'T-0', '--set', 'done')):
    said = made(0, *args)
    if 'index=behind' not in said or 'the write was made (' not in said:
        fail(f'{args} does not say the index is behind and what it wrote\n{said}')
# A run the held index has never seen is found on disk (#1772).
new = made(0, 'checkpoint', '--new-run', '--project', 'demo', '--task', 'unseen', '--note', 'a',
           session='unseen')
unseen = re.search(r'run-\d{8}T\d{6}Z-[0-9a-f]+', new).group(0)
month = f'{unseen[4:8]}-{unseen[8:10]}'
for args in (('checkpoint', '--note', 'b'), ('gate', 'run', 'passes'), ('plan', 'set', 'work'),
             ('plan', 'advance')):
    made(0, *args, session='unseen')
cp_dir = f'{KB}/runs/{month}/{unseen}/checkpoints'
entries_text = ' '.join(open(f'{cp_dir}/{f}').read() for f in sorted(os.listdir(cp_dir)))
if 'b' not in entries_text.split():
    fail('the entry is not in the run')
if 'no run run-none in the KB' not in made(3, 'checkpoint', '--run', 'run-none', '--note', 'c'):
    fail('a run that is not there is not refused as before')
os.makedirs(f'{KB}/runs/run-empty')
said = made(3, 'checkpoint', '--run', 'run-empty', '--note', 'c')
if 'cannot tell whether run run-empty' not in said:
    fail('a run that does not read is said not to be there')
os.rmdir(f'{KB}/runs/run-empty')
# A judgment that is not met stays 2.
made(2, 'gate', 'run', 'breaks')
for conn in held:
    conn.rollback()
    conn.close()

FAILED = []


def writer(n):
    # Each in a session and a run of its own.
    code, said = kb('checkpoint', '--new-run', '--project', 'demo', '--task', f'w{n}',
                    '--note', 'start', session=f'w{n}')
    if code != 0:
        FAILED.append(f'new run: exit {code}\n{said}')
    for round_ in range(4):
        for args in (('checkpoint', '--note', f'writer {n} round {round_}'),
                     ('record', 'ticket', f'WR-{n}{round_}', '--title', 'x'),
                     ('gate', 'run', 'passes')):
            code, said = kb(*args, session=f'w{n}')
            if code != 0:
                FAILED.append(f'{args}: exit {code}\n{said}')


writers = [threading.Thread(target=writer, args=(n,)) for n in range(10)]
for one in writers:
    one.start()
for one in writers:
    one.join()
if FAILED:
    fail(f'{len(FAILED)} of 120 writes did not exit 0\n{FAILED[0]}')
# Two callers with no session: the shared pointer is the last one's run.
TAKEN = 'was selected by the shared pointer, which any caller on this clone sets'
made(0, 'checkpoint', '--new-run', '--project', 'demo', '--task', 'one', '--note', 'a', session=None)
made(0, 'plan', 'set', 'work', session=None)
two = made(0, 'checkpoint', '--new-run', '--project', 'demo', '--task', 'two', '--note', 'b',
           session=None)
run = next(word for word in two.split() if word.startswith('run-'))
for args, code in ((('checkpoint', '--note', 'meant for one'), 0),
                   (('gate', 'run', 'passes'), 0),
                   (('gate', 'run', 'breaks'), 2)):
    said = made(code, *args, session=None)
    if f'run {run} {TAKEN}' not in said:
        fail(f'{args} does not say whose pointer chose the run\n{said}')
made(0, 'plan', 'set', 'work', session=None)
said = made(0, 'plan', 'advance', session=None)
if f'run {run} {TAKEN}' not in said:
    fail(f'plan advance does not say whose pointer chose the run\n{said}')
if 'selected by' in made(0, 'checkpoint', '--run', run, '--note', 'named', session=None):
    fail('a named run is said to be selected')
# The note is stderr's alone, so no form of the answer changes.
ran = subprocess.run([WRITFOLD, 'kb', 'checkpoint', '--note', 'as json', '--json', '--kb', KB],
                     cwd=KB, env=ENV, capture_output=True, text=True)
if ran.returncode or TAKEN not in ran.stderr or 'selected by' in ran.stdout:
    fail(f'--json: {ran.returncode}\n{ran.stdout}\n{ran.stderr}')
if TAKEN not in made(0, 'propose', 'ticket', 'WR-9', '--title', 'nine', '--status', 'todo', session=None):
    fail('propose does not say whose pointer chose the run')
if 'selected by' in made(0, 'checkpoint', '--note', 'its own', session='one'):
    fail('a session is told of the shared pointer')
# The case a KB that commits has (#1724), shown as it is: another writer's
# commit lands while a gate on the KB itself runs, and the run is unknown.
git('config', 'user.name', 't')
git('config', 'user.email', 't@example.invalid')
put('.writfold/gates/moves.toml',
    'schema = "writfold-gate/1"\nid = "moves"\nversion = 1\nclass = "mechanical"\ntimeout_seconds = 30\n'
    'scope = ["docs/**"]\nargv = ["git", "commit", "-q", "--allow-empty", "-m", "another writer"]\n'
    'accept = ["satisfied"]\n')
git('add', '-A')
git('commit', '-qm', 'a gate another writer commits under')
said = made(2, 'gate', 'run', 'moves')
if 'HEAD moved from ' not in said or 'run the gate again' not in said:
    fail(f'a commit under a running gate is not named\n{said}')
print('made: ok')
