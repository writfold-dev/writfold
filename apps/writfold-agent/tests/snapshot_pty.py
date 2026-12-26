"""A commit on a branch from a child's own tree (#1440), through tmux.

    python3 snapshot_pty.py path/to/writfold-agent path/to/writfold

The tree of a child stands on a snapshot of the files the operator had not
committed. A branch made from there starts at their commit and holds what the
child changed: each case pushes every branch into a bare repository and reads
it. Exits 1 on the first failure.
"""
import http.server
import json
import os
import re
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



# What each agent does, one call for each of its requests, then it answers.
# A step may be made from what the request holds.
SCRIPT = {}


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get('Content-Length', '0'))).decode()
        REQUESTS.append(body)
        done = body.count('"function_call_output"')
        role = next((r for r in ('PARENT-ASK', 'CHILD-ASK', 'GRAND-ASK') if r in body), None)
        steps = SCRIPT.get(role, [])
        stream = steps[done] if done < len(steps) else TEXT
        if callable(stream):
            stream = stream(body)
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



TOOLS = ('read', 'edit', 'commit', 'worktree', 'run', 'spawn')
KEPT = ('LINE-UNCOMMITTED', 'LINE-UNTRACKED')


def spawn(prompt, **more):
    return calls('spawn', dict({'profile': 'maker', 'prompt': prompt, 'tree': 'own'}, **more))


def commit(path, branch=None):
    args = {'message': 'work', 'paths': [path]}
    if branch:
        args['branch'] = branch
    return calls('commit', args)


EDIT = calls('edit', {'path': 'made', 'create': 'made by the child\n'})
ADOPT = calls('adopt', {'agent': 'main/maker'})


def outputs():
    """What the tools said, in order, each once."""
    seen = []
    for body in REQUESTS:
        for item in json.loads(body).get('input', []):
            if item.get('type') == 'function_call_output' and item['output'] not in seen:
                seen.append(item['output'])
    return '\n'.join(seen)


class Case:
    def __init__(self, name, dirty=True):
        """A project with a KB in it, one file changed and one not yet added."""
        kb, run, git = repository(name)
        self.name, self.run = name, run
        self.proj = os.path.join(ROOT, name + '.proj')
        os.makedirs(self.proj)
        self.git('init', '-q', '-b', 'main')
        for key, value in (('user.name', 'p'), ('user.email', 'p@example.invalid')):
            self.git('config', key, value)
            git('git', 'config', key, value)
        put(f'{self.proj}/notes.txt', 'base\n')
        self.git('add', '-A')
        self.git('commit', '-qm', 'notes')
        for tool in TOOLS:
            put(f'{kb}/.writfold/tools/{tool}.toml',
                f'schema = "writfold-tool/1"\nid = "{tool}"\ndescription = "{tool}."\n')
        put(f'{kb}/.writfold/agents/maker.toml',
            'schema = "writfold-agent-profile/2"\nid = "maker"\ndescription = "Makes."\n'
            f'tools = {json.dumps(list(TOOLS))}\ninstructions = "Work."\n')
        put(f'{kb}/.writfold/plans/look.toml',
            'schema = "writfold-plan/1"\nname = "look"\nsteps = [\n  "review: deliver:pr-comment",\n]\n')
        git(WRITFOLD, 'kb', 'plan', 'use', 'look', '--run', run)
        # The KB is a folder of the project.
        shutil.rmtree(f'{kb}/.git')
        self.kb = f'{self.proj}/kb'
        shutil.move(kb, self.kb)
        self.git('add', '-A')
        self.git('commit', '-qm', 'kb')
        if dirty:
            put(f'{self.proj}/notes.txt', 'base\nLINE-UNCOMMITTED\n')
            put(f'{self.proj}/draft.txt', 'LINE-UNTRACKED\n')
        self.head = self.git('rev-parse', 'HEAD').strip()

    def git(self, *args):
        return subprocess.check_output(('git', *args), cwd=self.proj, text=True,
                                       stderr=subprocess.STDOUT)

    def play(self, script, session=None, flags=''):
        SCRIPT.clear()
        SCRIPT.update(script)
        REQUESTS.clear()
        own_home.kill_server(SOCK)
        tmux('new-session', '-d', '-x', '200', '-y', '50', '-c', self.proj, 'sh', '-c',
             f'OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
             f'"{AGENT}" --kb "{self.kb}" --run {self.run} --session {session or "s-" + self.name} --model openai --open {flags}; '
             'echo "exit=$?"; sleep 120')
        wait_until('the status line', lambda: 'shift+tab' in shown())
        ask('PARENT-ASK')
        want = len(script['PARENT-ASK'])
        wait_until('the parent done', lambda: any(
            'PARENT-ASK' in body and body.count('"function_call_output"') >= want
            for body in REQUESTS), 240)
        time.sleep(1)
        leave()

    def branches_hold_no_more(self):
        bare = os.path.join(ROOT, self.name + '.bare')
        subprocess.check_output(['git', 'init', '-q', '--bare', bare])
        self.git('push', '-q', '--all', bare)
        log = subprocess.check_output(['git', '-C', bare, 'log', '--all', '-p'], text=True)
        for line in KEPT:
            if line in log:
                fail(f'a branch holds {line}: {self.git("log", "--branches", "--oneline")}')

    def parent_of(self, branch):
        return self.git('rev-parse', f'{branch}^').strip()


def said(*words):
    heard = outputs()
    for word in words:
        if word not in heard:
            fail(f'nothing said {word!r}:\n{heard}')


# A child commits on a branch, and the parent adopts what it wrote.
case = Case('commit')
case.play({'PARENT-ASK': [spawn('CHILD-ASK'), ADOPT],
           'CHILD-ASK': [EDIT, commit('made', 'topic')]})
if 'do not commit or push from here' not in outputs():
    fail('the child was not told to hand its work in by finishing')
case.branches_hold_no_more()
if case.parent_of('topic') != case.head:
    fail('the branch does not start at the operator\'s commit')
if case.git('show', '--name-only', '--format=', 'topic').split() != ['made']:
    fail('the commit holds more than what was named')
said('the branch holds this commit alone', 'adopted main/maker')
if open(f'{case.proj}/made').read() != 'made by the child\n':
    fail('the work was not adopted')
print('ok   a child\'s branch starts at your commit, and its work is still adopted')

# A file both changed: no commit, and it is named.
case = Case('both')
case.play({'PARENT-ASK': [spawn('CHILD-ASK')],
           'CHILD-ASK': [calls('read', {'path': 'notes.txt'}),
                         calls('edit', {'path': 'notes.txt', 'before': 'base', 'after': 'child'}),
                         commit('notes.txt', 'topic')]})
case.branches_hold_no_more()
said('uncommitted changes in "notes.txt"')
if case.git('for-each-ref', '--format=%(refname)', 'refs/heads').split() != ['refs/heads/main']:
    fail('a branch was made')
print('ok   a file you and the child both changed is not committed, and is named')

# A child of a child.
case = Case('grand')
case.play({'PARENT-ASK': [spawn('CHILD-ASK', requests=10)],
           'CHILD-ASK': [spawn('GRAND-ASK')],
           'GRAND-ASK': [EDIT, commit('made', 'grand')]})
case.branches_hold_no_more()
if case.parent_of('grand') != case.head:
    fail('the branch does not start at the operator\'s commit')
print('ok   the same for a child of a child')


def worktree(word, branch, path):
    """A `worktree` whose base is the `word` of the child's report."""
    def step(body):
        line = body.split('# tree=own ')[1]
        base = line.split(f'{word}=')[1][:12]
        return calls('worktree', {'branch': branch, 'path': path, 'base': base})
    return step


# A commit with no branch, then `worktree` at the snapshot and on top of it.
case = Case('worktree')
case.play({'PARENT-ASK': [spawn('CHILD-ASK'),
                          worktree('base', 'at-base', '../at-base'),
                          worktree('commit', 'on-top', '../on-top'), ADOPT],
           'CHILD-ASK': [EDIT, commit('made')]})
case.branches_hold_no_more()
if case.git('rev-parse', 'at-base').strip() != case.head:
    fail('a worktree at the snapshot does not start at the operator\'s commit')
said('the base holds a snapshot', 'adopted main/maker')
if 'on-top' in case.git('for-each-ref', 'refs/heads'):
    fail('a branch was made on top of a snapshot')
print('ok   a worktree starts at your commit, never on a snapshot')
print('ok   what a child committed itself is still adopted')

# Nothing uncommitted: the branch still holds only what was approved, also
# after more work and the seal.
case = Case('clean', dirty=False)
case.play({'PARENT-ASK': [spawn('CHILD-ASK')],
           'CHILD-ASK': [EDIT, commit('made', 'topic'),
                         calls('edit', {'path': 'later', 'create': 'not approved\n'})]})
if case.git('show', '--name-only', '--format=', 'topic').split() != ['made']:
    fail('the commit holds more than what was named')
if case.parent_of('topic') != case.head or 'later' in case.git('log', '--branches', '--name-only'):
    fail(f'a branch holds more than was approved: {case.git("log", "--branches", "--name-only")}')
print('ok   with a clean tree a branch holds only what was approved')

# A later session: the parent names the commit an earlier one reported.
case = Case('later')
case.play({'PARENT-ASK': [spawn('CHILD-ASK')], 'CHILD-ASK': [EDIT]})
report = re.search(r'# tree=own base=(\w+) commit=(\w+)', outputs())
for at, word in enumerate(report.groups()):
    case.play({'PARENT-ASK': [calls('worktree', {'branch': f'late-{at}', 'path': f'../late-{at}',
                                                 'base': word})]}, session=f's-after-{at}')
    said('no branch is made there')
case.branches_hold_no_more()
print('ok   another session knows a snapshot by its message')

# A work folder's repository has no commit of a snapshot: a worktree there.
case = Case('folder')
other = os.path.join(ROOT, 'other')
os.makedirs(other)
for args in (('init', '-q', '-b', 'main'),
             ('-c', 'user.name=o', '-c', 'user.email=o@example.invalid',
              'commit', '-q', '--allow-empty', '-m', 'o')):
    subprocess.check_output(('git', *args), cwd=other)
case.play({'PARENT-ASK': [spawn('CHILD-ASK'),
                          calls('worktree', {'repository': other, 'branch': 'beside',
                                             'path': '../beside', 'base': 'HEAD'})],
           'CHILD-ASK': [EDIT]}, flags=f'--work "{other}"')
if 'beside' not in subprocess.check_output(('git', 'branch'), cwd=other, text=True):
    fail(f'no worktree in the work folder:\n{outputs()}')
print('ok   a worktree of a work folder is made after a child with a snapshot')

own_home.kill_server(SOCK)
print('snapshot: all ok')
