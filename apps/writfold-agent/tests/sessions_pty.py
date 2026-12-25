"""Earlier sessions from a terminal (#849), through tmux.

    python3 sessions_pty.py path/to/writfold-agent path/to/writfold

Against a server on this machine: a session, /new, a second session, then
/resume back to the first (its transcript shown again, its ID in the status
box, its conversation in the next request); `--resume` opens the last one;
a second process on a session that is open is refused, and opens it once the
first was killed; a damaged journal is an off row and is refused by name; a
command that changes the session is refused while a turn runs. Exits 1 on
the first failure.
"""
import http.server
import json
import os
import re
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
STREAMS = [open(os.path.join(FIXTURES, name), 'rb').read() for name in ('text.sse',)]
REQUESTS = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append((self.headers.get('Authorization'), self.rfile.read(length).decode()))
        SLOW.wait(20)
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
run('git', 'init', '-q', '-b', 'fix/limit')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/src/config.rs', 'pub const DEFAULT_MS: u64 = 5;\n')
put(f'{KB}/AGENTS.md', 'In this project a plover is a flaky test.\n')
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



JOURNALS = f'{KB}/.git/writfold/journal'
SLOW = threading.Event()
SLOW.set()


def command(extra):
    return (f'HOME={ROOT}/home OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
            f'"{AGENT}" --kb "{KB}" {extra}')


def start(name, extra):
    tmux('new-session', '-d', '-s', name, '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
         command(extra) + '; echo "exit=$?"; sleep 120')


def pane(name):
    return tmux('capture-pane', '-p', '-S', '-200', '-t', name)


def until(name, word, tries=60):
    for _ in range(tries):
        if word in pane(name):
            return
        time.sleep(0.25)
    print(pane(name))
    fail(f'{name} never showed: {word}')


def bar(name):
    """The status line, as it is now."""
    return own_home.status_line(pane(name))


def until_bar(name, word):
    for _ in range(60):
        if word.replace(' · ', ' ') in bar(name):
            return
        time.sleep(0.25)
    print(pane(name))
    fail(f'{name}: the status box never said {word}')


def session_id(name):
    """The session's ID, as `/status` says it."""
    before = pane(name).count('session  ')
    line(name, '/status')
    for _ in range(60):
        shown = pane(name)  # one capture: two may see two screens
        said = re.findall(r'^\s*session\s+(\S+) · ', shown, re.M)
        if shown.count('session  ') > before and said:
            return said[-1]
        time.sleep(0.25)
    print(pane(name))
    fail(f'{name}: /status named no session')


def line(name, words):
    tmux('send-keys', '-t', name, '-l', words)
    time.sleep(0.4)
    tmux('send-keys', '-t', name, 'Enter')


def asked(count):
    for _ in range(60):
        if len(REQUESTS) >= count:
            return json.loads(REQUESTS[count - 1][1])['input']
        time.sleep(0.25)
    fail(f'request {count} was never sent')


start('one', f'--run {RUN} --session first')
until_bar('one', 'esc esc rewind')
line('one', '/resume')
until('one', 'no earlier session in this work tree')
tmux('send-keys', '-t', 'one', 'C-c')
time.sleep(0.4)
line('one', 'Check the first thing.')
until('one', 'Café is open.')
time.sleep(1)
until_bar('one', 'esc esc rewind')
print('ok   a first session, with none before it')

second = subprocess.run(['sh', '-c', command(f'--run {RUN} --resume first')], cwd=KB,
                        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
if second.returncode != 2 or 'session first cannot open: open in another terminal' not in second.stdout:
    fail(f'a second process was not refused: {second.returncode} {second.stdout}')
second = subprocess.run(['sh', '-c', command(f'--run {RUN} --session first --prompt hello')], cwd=KB,
                        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
if second.returncode == 0 or 'open in another terminal' not in second.stdout or len(REQUESTS) != 1:
    fail(f'--session on an open one was not refused: {second.stdout}')
print('ok   a second process on an open session is refused, by either flag')

tmux('send-keys', '-t', 'one', 'BTab')
time.sleep(0.6)
tmux('send-keys', '-t', 'one', 'BTab')
until_bar('one', 'confirm')
line('one', '/new')
time.sleep(1)
fresh = session_id('one')
if fresh == 'first' or len(fresh) != 8:
    fail(f'/new gave no new session: {fresh}')
until_bar('one', 'confirm')
line('one', '/approvals')
until('one', 'no approval')
line('one', 'Check the second thing.')
if any('first thing' in json.dumps(item) for item in asked(2)):
    fail('the new session remembers the old one')
for _ in range(60):
    if pane('one').count('Café is open.') == 2:
        break
    time.sleep(0.25)
time.sleep(0.5)
print('ok   /new: a new ID, an empty conversation, confirm mode kept')

put(f'{JOURNALS}/session-broken.jsonl',
    open(f'{JOURNALS}/session-first.jsonl').read() + '{broken\n')
run('git', 'checkout', '-q', '-b', 'moved')
line('one', '/resume')
until('one', '1 prompt   settled')
until('one', 'the journal is damaged at line')
print('ok   the list: how each ended, and a damaged one that is off')
tmux('send-keys', '-t', 'one', '-l', 'first')
time.sleep(0.5)
tmux('send-keys', '-t', 'one', 'Enter')
until('one', 'the branch moved: fix/limit → moved')
shown = pane('one')
if shown.count('Check the first thing.') < 2:
    fail('the transcript was not shown again')
line('one', 'And now?')
again = json.dumps(asked(3))
for word in ('Check the first thing.', 'This is a resumed session.'):
    if word not in again:
        fail(f'the resumed request lacks: {word}')
if 'second thing' in again:
    fail('the resumed session holds the other one')
print('ok   /resume: the transcript, the conversation, and what moved')
time.sleep(1)
line('one', '/resume broken')
tmux('send-keys', '-t', 'one', 'Enter')
until('one', '  the journal is damaged at line')
if session_id('one') != 'first':
    fail('a refused /resume ended the session')
print('ok   a damaged session is refused and ends nothing')

SLOW.clear()
line('one', 'Something slow.')
asked(4)
line('one', '/new')
until('one', 'a turn is running: press esc')
SLOW.set()
time.sleep(1)
print('ok   /new waits for the turn')

def program(extra):
    """A `--prompt` turn: its exit code and what it printed."""
    done = subprocess.run(['sh', '-c', command(f'--run {RUN} {extra}')], cwd=KB,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    return done.returncode, done.stdout


REFUSED = 'was opened at a terminal; a sitting with no operator continues only its own sessions; next: start a new one'
MET = 'A program had this session.'
sent = len(REQUESTS)
for flags in ('--resume', '--session'):
    # The second session: a person had it, and nothing holds it now.
    code, said = program(f'{flags} {fresh} --prompt hello')
    if code != 2 or f'session {fresh} {REFUSED}' not in said or len(REQUESTS) != sent:
        fail(f'{flags}: a program went on with a session a person had: {code} {said}')
code, said = program('--session robot --prompt "Review it."')
if code != 0:
    fail(f'a program\'s own session did not start: {code} {said}')
code, said = program('--resume --prompt "And the error path?"')
if code != 0 or 'Review it.' not in REQUESTS[-1][1] or 'first thing' in REQUESTS[-1][1]:
    fail(f'a program\'s bare --resume did not take its own: {code} {said}')
print('ok   a program goes on with its own sessions only, by ID or bare')

pid = subprocess.check_output(['pgrep', '-f', '--', f'{AGENT} --kb {KB} --run {RUN} --session first'],
                              text=True).split()
for one in pid:
    if open(f'/proc/{one}/comm').read().startswith('writfold-agent'):
        os.kill(int(one), 9)
time.sleep(0.5)
tmux('new-session', '-d', '-s', 'two', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
     f'HOME={ROOT}/home OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state "{WRITFOLD}" --resume --kb "{KB}"; '
     'echo "exit=$?"; sleep 120')
until('two', 'Something slow.')
print('ok   writfold --resume opens the last one a person had, after its process was killed')
if MET in pane('two'):
    fail('a person\'s own session was called a program\'s')
line('two', '/resume')
until('two', 'by a program')
print('ok   the list marks the session only programs had')
tmux('send-keys', '-t', 'two', '-l', 'robot')
time.sleep(0.5)
tmux('send-keys', '-t', 'two', 'Enter')
until('two', MET)
if session_id('two') != 'robot':
    fail('the list opened another session')
# Left without a prompt: the opening alone takes it.
subprocess.call(['tmux', '-S', SOCK, 'kill-session', '-t', 'two'])
time.sleep(1)
code, said = program('--resume robot --prompt "Again?"')
if code != 2 or f'session robot {REFUSED}' not in said:
    fail(f'a session a person opened still went on: {code} {said}')
print('ok   a person who opens a program\'s session is told, and the program is refused')
own_home.kill_server(SOCK)
