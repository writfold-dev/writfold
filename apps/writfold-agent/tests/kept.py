"""The two yeses a mode keeps (#1297), through tmux.

    python3 kept.py path/to/writfold-agent path/to/writfold

In `flow` the first command that asks for the network raises a box that asks
for the whole session; after a yes the status line says `network on`, the
next such command runs with no box, a resume keeps it and says so, `auto`
does not read it and `/forget` ends it. In `auto` the box of a commit has
"This branch" ticked: later commits on that branch run with no box, a commit
on another branch or after a rename is asked, and `confirm` asks every
commit and offers no tick. Exits 1 on the first failure.
"""
import http.server
import json
import os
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
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
READ = open(os.path.join(FIXTURES, 'call.sse')).read()
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
# Outside the work tree, and in /tmp, which a contained command has its own of.
OUTSIDE = os.path.join(ROOT, 'outside.txt')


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


def net(n):
    return calls('run', {'command': f'echo net-{n}', 'network': True, 'why': 'a crate is missing'})


def write(n):
    return calls('run', {'command': f'echo {n} >> src/config.rs; echo wrote-{n}', 'write': True})


def commit(n):
    return calls('commit', {'message': f'commit {n}', 'paths': ['src/config.rs']})


# A turn is one prompt: its calls, then the text that ends it.
NETS = [net(1), TEXT, net(2), TEXT, net(3), TEXT, net(4), TEXT, net(5), TEXT]
COMMITS = [write(1), commit(1), TEXT, write(2), commit(2), TEXT, write(3), commit(3), TEXT,
           write(4), commit(4), TEXT, commit(4), TEXT]
STREAMS = list(NETS)


REQUESTS = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append((self.headers.get('Authorization'), self.rfile.read(length).decode()))
        stream = STREAMS[min(len(REQUESTS), len(STREAMS)) - 1]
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


def run(*cmd, cwd=KB):
    return subprocess.check_output(cmd, cwd=cwd, text=True, stderr=subprocess.STDOUT)


os.makedirs(KB)
run('git', 'init', '-q', '-b', 'main')
run('git', 'config', 'user.name', 't')
run('git', 'config', 'user.email', 't@example.invalid')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/src/config.rs', 'pub const DEFAULT_MS: u64 = 5;\n')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
out = subprocess.check_output([WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo',
                               '--task', 'review', '--note', 'start'], cwd=KB, text=True)
RUN = next(word for word in out.split() if word.startswith('run-'))


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-S', '-200').splitlines()


def fail(what):
    print('FAIL:', what)
    print('\n'.join(screen()))
    own_home.kill_server(SOCK)
    sys.exit(1)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if any(word in line for line in screen()):
            return
    fail(f'never showed: {word}')




def start(session, more='', env='', width=110):
    tmux('new-session', '-d', '-x', str(width), '-y', '40', '-c', KB, 'sh', '-c',
         f'{env} OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
         f'"{AGENT}" --kb "{KB}" --run {RUN} --session {session} --model openai {more}; '
         'echo "exit=$?"; sleep 120')
    time.sleep(1.2)


def leave():
    tmux('send-keys', 'C-c')
    tmux('send-keys', 'C-c')
    wait_for('exit=')
    own_home.kill_server(SOCK)
    time.sleep(0.3)


def shown():
    return '\n'.join(screen())


def status():
    """The status line: the mode's name and what it asks stand in it."""
    return own_home.status_line(shown())


def wait_status(word):
    for _ in range(40):
        time.sleep(0.25)
        if f" {word.replace(' · ', ' ')} " in f' {status()} ':
            return
    fail(f'the status line never showed {word}: {status()!r}')


def shift_tab(to):
    tmux('send-keys', 'BTab')
    wait_status(to)


def typed(words):
    tmux('send-keys', '-l', words)
    time.sleep(0.3)
    tmux('send-keys', 'Enter')


def asked(n):
    """Wait for the model's `n`th request: the call before it has answered."""
    for _ in range(80):
        time.sleep(0.25)
        if len(REQUESTS) >= n:
            return
    fail(f'the model was never asked a {n}th time')


def yes():
    time.sleep(1.0)
    tmux('send-keys', 'Up')
    time.sleep(0.8)
    tmux('send-keys', 'Enter')


def no():
    time.sleep(1.0)
    tmux('send-keys', 'Escape')


def commits():
    return int(run('git', 'rev-list', '--count', 'HEAD').strip())


def asked_to(words, what):
    wait_for(words)
    print(f'ok   {what}')


start('s-kept', '--mode flow')
wait_status('flow · asks to leave the sandbox')
typed('fetch it')
wait_for('wants the network for this session')
for words in ('every contained command may send and receive, any host',
              'services on this machine and on its network',
              'your home folder and your sign-ins, as before',
              'switch the network on for this session',
              'keep it off; this call does not run'):
    if words not in ' '.join(shown().replace('│', ' ').split()):
        fail(f'the box does not say: {words}')
if 'This command' in shown():
    fail('the box of the network offers words beside the session')
print('ok   flow asks for the network of the session, in plain words')
yes()
asked(2)
wait_status('flow · network on')
print('ok   a yes switches the network on, and the status line says so')
typed('again')
asked(4)
if 'net-2' not in REQUESTS[3][1]:
    fail('the second command did not run with no box')
print('ok   the next command with the network runs with no box')
typed('/mode auto')
wait_status('auto')
if 'network on' in status():
    fail('auto says network on')
typed('in auto')
asked_to('wants to use the network', 'auto does not read the yes of flow')
if 'This command' not in shown():
    fail('the ordinary box does not offer the words of the command')
no()
asked(6)
typed('/mode flow')
wait_status('flow · network on')
print('ok   back in flow the yes is in force')
leave()

start('s-kept', '--mode flow')
wait_for('network still on for this session, as approved')
wait_status('flow · network on')
print('ok   a resume keeps the network and says so')
typed('/forget 1')
wait_for('approval 1 revoked: the network is asked again')
wait_status('flow · asks to leave the sandbox')
typed('once more')
asked_to('wants the network for this session', '/forget ends it, and it is asked again')
no()
asked(8)
leave()

del REQUESTS[:]
STREAMS[:] = COMMITS
start('s-commit')
wait_status('auto')
before = commits()
typed('commit it')
wait_for('wants to make one local commit on')
if 'This branch' not in shown() or 'grant the 1 ticked' not in shown():
    fail('the commit box does not tick its branch')
yes()
asked(3)
if commits() != before + 1:
    fail('the first commit was not made')
print('ok   auto asks a commit with its branch ticked')
typed('commit again')
asked(6)
if commits() != before + 2:
    fail('the second commit on the branch was asked or not made')
print('ok   the next commit on that branch runs with no box')
run('git', 'switch', '-q', '-c', 'other')
typed('and here')
wait_for('wants to make one local commit on other')
no()
asked(9)
if commits() != before + 2:
    fail('a commit on another branch ran')
print('ok   another branch is asked')
run('git', 'switch', '-q', '-')
run('git', 'branch', '-m', 'renamed')
typed('after the rename')
wait_for('wants to make one local commit on renamed')
no()
asked(12)
print('ok   a renamed branch is asked')
run('git', 'branch', '-m', 'main')
typed('/mode confirm')
wait_status('confirm · asks before every change')
typed('once more')
wait_for('wants to make one local commit on main')
if 'This branch' in shown():
    fail('confirm offers the branch')
no()
asked(14)
if commits() != before + 2:
    fail('confirm ran a commit on an earlier yes')
print('ok   confirm asks every commit and offers no tick')
typed('/approvals')
wait_for('not asked, counted a call')
wait_for('held by auto: change 4')
print('ok   /approvals counts what auto held without asking')
leave()

# `/forget` typed while a turn runs holds from then: the next command asks.
slow = calls('run', {'command': 'sleep 6; echo net-2', 'network': True, 'why': 'a crate is missing'})
del REQUESTS[:]
STREAMS[:] = [net(1), TEXT, slow, net(3), TEXT]
start('s-mid', '--mode flow')
typed('fetch it')
wait_for('wants the network for this session')
yes()
asked(2)
wait_status('flow · network on')
typed('again')
asked(3)
time.sleep(1.5)
typed('/forget 1')
wait_for('approval 1 revoked: the network is asked again', 12)
if len(REQUESTS) != 3:
    fail('the revoke waited for the end of the running command')
print('ok   a revoke typed while a command runs is heard at once')
wait_for('wants the network for this session')
no()
asked(5)
print('ok   and the next command of the same turn asks again')
leave()
own_home.kill_server(SOCK)
server.shutdown()
print('kept: all ok')
