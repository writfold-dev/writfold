"""The trees of children that stay (#1440), through tmux.

    python3 kept_trees_pty.py path/to/writfold-agent path/to/writfold

A child that calls no tool still has what its tree left out said to its
parent. A tree whose commit fails is kept, one whose child still runs as the
session ends is sealed and its tree kept, `writfold trees` lists, shows,
removes and prunes what is kept, and a tree
that a killed or terminated session left is named at the next start, once. A
tree counts as named only once its line was printed. Exits 1 on the first
failure.
"""
import glob
import http.server
import json
import os
import shutil
import subprocess
import sys
import threading
import time

import own_home

# These look at the shell's scrollback; the full screen is full_pty.py's.
os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = own_home.binary(1)
WRITFOLD = own_home.binary(2)
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = own_home.folder()
SOCK = os.path.join(ROOT, 's.sock')
READ = open(os.path.join(FIXTURES, 'call.sse')).read()
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
# What the child does, one call for each of its requests, then it answers.
CHILD = []
REQUESTS = []


def calls(tool, args):
    """The recorded call, asking for `tool` with `args` in place of its read."""
    rows = []
    for event in READ.split('\n\n'):
        if 'function_call_arguments.delta' in event:
            continue
        head, _, data = event.partition('data: ')
        if not data:
            continue
        data = json.loads(data)
        if 'arguments' in data:
            data['arguments'] = json.dumps(args)
        if data.get('item', {}).get('type') == 'function_call':
            data['item']['name'] = tool
            if data['item']['arguments']:
                data['item']['arguments'] = json.dumps(args)
        rows.append(f'{head}data: {json.dumps(data)}\n\n')
    return ''.join(rows).encode()


SPAWN = calls('spawn', {'name': 'alpha', 'prompt': 'work on it', 'tree': 'own'})


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        body = self.rfile.read(length).decode()
        REQUESTS.append(body)
        done = body.count('"function_call_output"')
        if 'PARENT-ASK' in body:
            stream = SPAWN if done == 0 else TEXT
        else:
            stream = CHILD[done] if done < len(CHILD) else TEXT
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(stream)))
        self.end_headers()
        self.wfile.write(stream)

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)


def repository(name):
    """A KB under Git, and its run."""
    kb = os.path.join(ROOT, name)
    os.makedirs(kb)

    def run(*cmd):
        return subprocess.check_output(cmd, cwd=kb, text=True, stderr=subprocess.STDOUT)

    run('git', 'init', '-q')
    put(f'{kb}/inventory/assets/.gitkeep', '')
    run('git', 'add', '-A')
    run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'f')
    out = run(WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo', '--task', 'review',
              '--note', 'start')
    return kb, next(word for word in out.split() if word.startswith('run-')), run


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-J', '-S', '-200').splitlines()


def shown():
    return '\n'.join(screen())


def fail(what):
    print('FAIL:', what)
    print(shown())
    own_home.kill_server(SOCK)
    sys.exit(1)


def wait_until(what, met, tries=120):
    for _ in range(tries):
        time.sleep(0.25)
        if met():
            return
    fail(f'never: {what}')


def start(kb, run, session):
    own_home.kill_server(SOCK)
    tmux('new-session', '-d', '-x', '200', '-y', '50', '-c', kb, 'sh', '-c',
         f'OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
         f'"{AGENT}" --kb "{kb}" --run {run} --session {session} --model openai; '
         'echo "exit=$?"; sleep 120')
    wait_until('the status line', lambda: 'shift+tab' in shown())


def ask(words):
    tmux('send-keys', '-l', words)
    time.sleep(0.3)
    tmux('send-keys', 'Enter')


def leave():
    tmux('send-keys', 'C-c')
    tmux('send-keys', 'C-c')
    wait_until('the exit', lambda: 'exit=' in shown())


def trees(kb):
    return [path for path in glob.glob(f'{kb}/.git/writfold/child-trees/*') if os.path.isdir(path)]


def named(tree):
    return os.path.exists(f'{tree}.named')


def parent_heard():
    """The parent's requests after the spawn: they hold the child's report."""
    return [body for body in REQUESTS if 'PARENT-ASK' in body and 'function_call_output' in body]


# A child that calls no tool: its report still says what its tree left out.
kb, run, git = repository('quiet')
os.makedirs(f'{kb}/lib/inner')
git('git', 'init', '-q', 'lib/inner')
put(f'{kb}/lib/inner/work', 'w\n')
CHILD = []
REQUESTS.clear()
start(kb, run, 's-quiet')
ask('PARENT-ASK')
wait_until('the report', parent_heard)
if not any('left out when the tree was made' in body and 'lib/inner' in body
           for body in parent_heard()):
    fail('the parent was not told what the tree left out')
print('ok   the report of a child that calls no tool says what was left out')
leave()

# A commit that fails: the tree stays, and the report says where.
kb, run, git = repository('failed')
git('git', 'config', 'filter.boom.clean', 'false')
git('git', 'config', 'filter.boom.required', 'true')
put(f'{kb}/.git/info/attributes', '*.fail filter=boom\n')
CHILD = [calls('edit', {'path': 'x.fail', 'create': 'kept\n'})]
REQUESTS.clear()
start(kb, run, 's-failed')
ask('PARENT-ASK')
wait_until('the report', parent_heard)
if not any('commit=failed' in body and 'the tree is kept' in body for body in parent_heard()):
    fail('the parent was not told that the tree is kept')
[tree] = trees(kb)
if named(tree):
    fail('marked as named before the operator was told')
leave()
wait_until('the line at exit', lambda: 'in no commit of yours' in shown() and tree in shown())
wait_until('the mark', lambda: named(tree))
print('ok   the operator is told of it on the way out, and only then is it marked')
if [open(os.path.join(tree, 'x.fail')).read() for tree in trees(kb)] != ['kept\n']:
    fail(f'the tree is not there: {trees(kb)}')
print('ok   a tree whose commit fails is kept and its path said')

def command(kb, *args):
    """`writfold trees ARGS` in `kb`, with nobody to answer a question."""
    done = subprocess.run([WRITFOLD, 'trees', *args], cwd=kb, text=True, stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60)
    return done.returncode, done.stdout


def expect(kb, args, code, *words):
    got, out = command(kb, *args)
    if got != code or any(word not in out for word in words):
        fail(f'trees {args}: exit {got}, not {code} with {words}:\n{out}')


# A session that ends while a child runs: what the child wrote is sealed, the
# tree is kept, and the way out says how to take it.
kb, run, git = repository('running')
CHILD = [calls('edit', {'path': 'made', 'create': 'kept\n'}),
         calls('run', {'command': 'sleep 60'})]
REQUESTS.clear()
start(kb, run, 's-running')
ask('PARENT-ASK')
wait_until('the child at its command', lambda: any(
    os.path.exists(os.path.join(tree, 'made')) for tree in trees(kb)))
time.sleep(1)
expect(kb, ['rm', 's-running-1', '--yes'], 1, 'in use by a running session')
expect(kb, ['prune'], 0, '1 kept')
ask('/quit')
wait_until('the line', lambda: 'was not adopted' in shown() and 'git cherry-pick -n' in shown()
           and "children's trees kept: 1" in shown())
if git('git', 'for-each-ref', 'refs/writfold') or len(trees(kb)) != 1:
    fail(f'a ref was made, or the tree is gone: {trees(kb)}')
print('ok   a child still running as the session ends is sealed, and its tree kept')

# The kept tree is listed, shown, and removed only on the operator's word.
expect(kb, ['list'], 0, 's-running-1', 'not adopted')
expect(kb, ['show', 's-running-1'], 0, 'committed  "made"', 'git cherry-pick -n')
expect(kb, ['show', '../s-running-1'], 1, 'no kept tree is named')
expect(kb, ['prune'], 0, '1 kept')
expect(kb, ['rm', 's-running-1'], 1, '--yes')
if not trees(kb):
    fail('removed without a yes')
print('ok   list and show name it; prune keeps it; rm asks')
# The trees are the repository's: another work tree of it lists them too.
beside = f'{kb}.beside'
git('git', 'worktree', 'add', '-q', '--detach', beside)
expect(beside, ['list'], 0, 's-running-1')
git('git', 'worktree', 'remove', beside)
expect(kb, ['rm', 's-running-1', '--yes'], 0, 'removed "s-running-1"')
left = os.listdir(f'{kb}/.git/writfold/tree-locks')
if trees(kb) or glob.glob(f'{kb}/.git/writfold/child-trees/*') or 's-running' in left:
    fail(f'something is left: {left}')
if git('git', 'worktree', 'list').count('\n') != 1:
    fail('the work tree is still registered')
expect(kb, ['list'], 0, 'no child')
print('ok   rm --yes removes the tree, its notes and its lock')

# Trees where earlier releases made them, under the project's private
# directory and under a KB's elsewhere; a folder of the guard's is no tree.
here = f'{kb}/.git/writfold/trees/s-old-1'
there = f'{kb}.other/.git/writfold/trees/s-kb-1'
os.makedirs(f'{kb}/.git/writfold/trees/s-guard')
with open(f'{kb}/.git/writfold/trees/s-guard/c1.json', 'w') as out:
    out.write('{}')
git('git', 'worktree', 'add', '-q', '--detach', here)
git('git', 'init', '-q', f'{kb}.other')
git('git', 'worktree', 'add', '-q', '--detach', there)
git('git', '-C', there, '-c', 'user.name=t', '-c', 'user.email=t@example.invalid',
    'commit', '-q', '--allow-empty', '-m', 'on its own')
expect(kb, ['list'], 0, 's-old-1', 's-kb-1')
if 's-guard' in command(kb, 'list')[1]:
    fail('a folder of the guard is listed as a tree')
expect(kb, ['show', 's-kb-1'], 0, 'is in no branch')
expect(kb, ['prune'], 0, '2 kept')
expect(kb, ['rm', 's-old-1', '--yes'], 0, 'removed')
expect(kb, ['rm', 's-kb-1', '--yes'], 0, 'removed')
if not os.path.exists(f'{kb}/.git/writfold/trees/s-guard/c1.json'):
    fail('a state of the guard is gone')
shutil.rmtree(f'{kb}/.git/writfold/trees/s-guard')
print('ok   trees of earlier releases are listed, and no folder of the guard')

# Two trees of one name are told apart by their paths.
twins = [f'{kb}/.git/writfold/child-trees/s-two-1', f'{kb}/.git/writfold/trees/s-two-1']
for twin in twins:
    git('git', 'worktree', 'add', '-q', '--detach', twin)
expect(kb, ['rm', 's-two-1', '--yes'], 1, 'more than one', *twins)
for twin in twins:
    expect(kb, ['rm', twin, '--yes'], 0, 'removed "s-two-1"')
print('ok   two trees of one name are removed by path')

# A commit goes with its tree only when a ref that stays holds it.
for name, ref, stays in [('s-tag-1', 'refs/tags/held', False),
                         ('s-ours-1', 'refs/writfold/held', True),
                         ('s-local-1', 'refs/worktree/held', True)]:
    path = f'{kb}/.git/writfold/child-trees/{name}'
    git('git', 'worktree', 'add', '-q', '--detach', path)
    base = git('git', '-C', path, 'rev-parse', 'HEAD').strip()
    put(f'{path}.base', f'{base}\n{base}\n')
    git('git', '-C', path, '-c', 'user.name=t', '-c', 'user.email=t@example.invalid',
        'commit', '-q', '--allow-empty', '-m', name)
    git('git', '-C', path, 'update-ref', ref, 'HEAD')
    expect(kb, ['prune'], 0, '1 kept' if stays else f'removed "{name}"')
    if os.path.isdir(path) != stays:
        fail(f'{name} held by {ref}: {os.path.isdir(path)}')
    if stays:
        expect(kb, ['rm', name, '--yes'], 0, 'removed')
print('ok   prune counts any ref but our own and the tree\'s')

# A person's checkout called `writfold`, with work trees in a folder `trees`:
# none of them is a child's.
mine, _, git = repository('mine/writfold')
own = [f'{mine}/trees/feature-x', f'{mine}/trees/fix-2']
for path in own:
    git('git', 'worktree', 'add', '-q', '--detach', path)
    put(f'{path}/work', 'w\n')
expect(mine, ['list'], 0, 'no child')
for name in ['feature-x', 'fix-2', own[1]]:
    for yes in [[], ['--yes']]:
        expect(mine, ['rm', name, *yes], 1, 'no kept tree is named')
expect(mine, ['prune'], 0, '0 kept')
if not all(os.path.exists(f'{path}/work') for path in own):
    fail('a work tree of the person is gone')
if git('git', 'worktree', 'list').count('\n') != 3:
    fail('an entry of a work tree of the person is gone')
if os.path.exists(f'{mine}/tree-locks'):
    fail('a folder of locks was made beside the work trees')
print('ok   work trees of a checkout called writfold are left alone')

# A tree with nothing of its own, left by a killed session, is pruned.
kb, run, git = repository('empty')
CHILD = [calls('run', {'command': 'sleep 60'})]
REQUESTS.clear()
start(kb, run, 's-empty')
ask('PARENT-ASK')
wait_until('the tree', lambda: trees(kb))
time.sleep(1)
subprocess.run(['pkill', '-KILL', '-f', f'^{AGENT} --kb {kb} '], check=True)
wait_until('the exit', lambda: 'exit=' in shown())
expect(kb, ['prune'], 0, 'removed "s-empty-1"', '0 kept')
if trees(kb) or os.listdir(f'{kb}/.git/writfold/tree-locks'):
    fail('the empty tree or its lock stayed')
print('ok   prune removes what loses nothing, with the lock left behind')
CHILD = [calls('edit', {'path': 'made', 'create': 'kept\n'}),
         calls('run', {'command': 'sleep 60'})]

# A session that is killed, or terminated, while a child runs.
for how in ['KILL', 'TERM']:
    kb, run, git = repository(how)
    REQUESTS.clear()
    start(kb, run, f's-{how}')
    ask('PARENT-ASK')
    wait_until('the child at its command', lambda: any(
        os.path.exists(os.path.join(tree, 'made')) for tree in trees(kb)))
    subprocess.run(['pkill', f'-{how}', '-f', f'^{AGENT} --kb {kb} '], check=True)
    wait_until('the exit', lambda: 'exit=' in shown())
    [tree] = trees(kb)
    if named(tree):
        fail('a tree no line has named is marked')
    start(kb, run, f's-after-{how}')
    wait_until('the line about the tree', lambda: 'kept from an earlier session' in shown(), 40)
    if 'trees list' not in shown():
        fail('the line does not name the command')
    if tree not in shown() or '1 kept in all' not in shown():
        fail('the line does not name the tree and count it')
    wait_until('the mark', lambda: named(tree))
    leave()
    print(f'ok   a tree left by SIG{how} is named at the next start')
    start(kb, run, f's-later-{how}')
    time.sleep(1)
    if 'kept from an earlier session' in shown():
        fail('the tree is named a second time')
    if not os.path.exists(os.path.join(tree, 'made')):
        fail('the tree was removed')
    leave()
    print('ok   and only once')
own_home.kill_server(SOCK)
print('kept trees: all ok')
