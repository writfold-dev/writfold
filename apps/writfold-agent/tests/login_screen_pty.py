"""`/login` beside a box, through tmux (#1120).

    python3 login_screen_pty.py path/to/writfold-agent path/to/writfold

A refused key is said and not stored. Then `/login` is open while a turn runs,
and the turn comes to need the operator: the screen gives way, and nothing
typed for it answers the box: not an Enter or a `y` sent as it opens, and not
a paste that began before it, of which no letter reaches the prompt either.
The box then answers as ever. Exits 1 on the first failure.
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
BAD = 'sk-test-REFUSED-SENTINEL-0123456789'
KEY = 'sk-test-ENV-SENTINEL-0123456789'
ROOT = own_home.folder()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
AUTH = os.path.join(os.environ['XDG_CONFIG_HOME'], 'writfold', 'auth.json')
READ = open(os.path.join(FIXTURES, 'call.sse')).read()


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


EDIT = {'path': 'src/config.rs', 'before': '    let ms = 5;', 'after': '    let ms = 50;'}
RUN_ARGS = {'command': 'echo ran', 'write': True}
STREAMS = [READ.encode(), calls('edit', EDIT), calls('run', RUN_ARGS), open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()]
REQUESTS = []
# The first response and the third wait for the script.
ANSWER = threading.Event()
AGAIN = threading.Event()


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == '/models' and self.headers.get('Authorization') == f'Bearer {BAD}':
            return self.send_error(401)
        self.send_error(404)

    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append(self.rfile.read(length).decode())
        if len(REQUESTS) == 1:
            ANSWER.wait(60)
        if len(REQUESTS) == 3:
            AGAIN.wait(60)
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
run('git', 'init', '-q')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/src/config.rs', 'fn wait() {\n    let ms = 5;\n}\n')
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
    subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
    sys.exit(1)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if any(word in ' '.join(line.split()) for line in screen()):
            return
    fail(f'never showed: {word}')


def typed(text):
    tmux('send-keys', '-l', text)
    time.sleep(0.4)


def login():
    typed('/login')
    tmux('send-keys', 'Enter')
    wait_for('A key in the environment wins')


tmux('new-session', '-d', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
     f'OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-screen --model openai; '
     'echo "exit=$?"; sleep 120')
time.sleep(1.2)

tmux('send-keys', 'BTab')
time.sleep(0.6)
tmux('send-keys', 'BTab')
wait_for('confirm')
login()
wait_for('OpenAI ● environment key')
tmux('send-keys', 'x')
wait_for('set by OPENAI_API_KEY in the environment; unset it there')
tmux('send-keys', 'Enter')
wait_for('2 Paste an API key')
tmux('send-keys', '2')
wait_for('enter checks it')
typed(BAD)
tmux('send-keys', 'Enter')
wait_for('refused the key (401). Nothing was stored.')
if os.path.exists(AUTH) and BAD in open(AUTH).read():
    fail('a refused key was stored')
if any(BAD in line for line in screen()):
    fail('the key is on the screen')
tmux('send-keys', 'Escape')
wait_for('2 Paste an API key')
tmux('send-keys', 'Escape')
wait_for('A key in the environment wins')
tmux('send-keys', 'Escape')
time.sleep(0.5)
print('ok   a refused key is said and not stored')

typed('raise the limit')
tmux('send-keys', 'Enter')
for _ in range(80):
    if REQUESTS:
        break
    time.sleep(0.25)
login()
# A paste begins on the screen and ends on the box.
tmux('send-keys', '-l', '\x1b[200~sk-PASTED-')
ANSWER.set()
wait_for('run this call, once')
tmux('send-keys', '-l', 'SENTINEL\x1b[201~')
tmux('send-keys', 'Enter')
tmux('send-keys', 'y')
time.sleep(2.0)
shown = '\n'.join(screen())
if 'run this call, once' not in shown or len(REQUESTS) != 2:
    fail('the box was answered by keys meant for the screen')
if 'let ms = 50;' in open(f'{KB}/src/config.rs').read():
    fail('the edit was applied without an answer')
if 'PASTED' in shown or 'SENTINEL' in shown:
    fail('a paste that began on the screen reached the prompt')
print('ok   the screen gave way, and what was typed for it answered nothing')
tmux('send-keys', 'y')
# The same without bracketed paste: a key arrives as characters, one read at a
# time, across the moment, and ends in Enter.
for _ in range(80):
    if len(REQUESTS) == 3:
        break
    time.sleep(0.25)
login()
for count, letter in enumerate('sk-proj-ynynynyn1234567890abcdefghij'):
    if count == 5:
        AGAIN.set()
    tmux('send-keys', '-l', letter)
    time.sleep(0.08)
tmux('send-keys', 'Enter')
time.sleep(2.0)
shown = '\n'.join(screen())
if 'run this call, once' not in shown or len(REQUESTS) != 3:
    fail('a key typed across the moment answered the box')
if 'sk-proj' in shown or 'abcdefghij' in shown:
    fail('a key typed across the moment reached the prompt')
print('ok   a key typed as characters across the moment answers nothing')
tmux('send-keys', 'y')
wait_for('Café is open.')
if 'let ms = 50;' not in open(f'{KB}/src/config.rs').read():
    fail('the approved edit was not applied')
for word in ('PASTED', 'sk-proj', BAD):
    journal = open(f'{KB}/.git/writfold/journal/session-s-screen.jsonl').read()
    if word in journal or any(word in body for body in REQUESTS):
        fail('what was typed for the screen reached the journal or the provider')
print('ok   the box answers as ever, and nothing typed reached the journal or the provider')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
