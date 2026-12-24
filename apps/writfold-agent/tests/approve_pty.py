"""An answered permission box, through tmux.

    python3 approve_pty.py path/to/writfold-agent path/to/writfold

In `confirm` mode the model edits a file and then runs a command. The box
for the edit shows its rows; `y` applies it, and what the edit returned is
what the model is given, not why it had to ask. The box is gone while the
approved command runs, a key pressed then never answers the next box, a digit on
the row that takes words waits for them, and output keeps its indentation. Exits 1 on the
first failure.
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
RUN_ARGS = {'command': 'sleep 3; printf "def a():\\n    return 1\\n"', 'write': True}
AGAIN = {'command': 'echo second > /dev/null; echo done', 'write': True}
STREAMS = [READ.encode(), calls('edit', EDIT), calls('run', RUN_ARGS), calls('run', AGAIN),
           open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()]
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
        if any(word in line for line in screen()):
            return
    fail(f'never showed: {word}')


tmux('new-session', '-d', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
     f'OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-approve --model openai; '
     'echo "exit=$?"; sleep 120')
time.sleep(1.2)


def status():
    return next((line for line in reversed(screen()) if line.startswith('│  ') and ('auto' in line or 'confirm' in line)), '')


def wait_status(word):
    for _ in range(40):
        time.sleep(0.25)
        if word in status():
            return
    fail(f'the status line never showed {word}: {status()!r}')


def given(count):
    """The tool results in the last request, once `count` requests came."""
    for _ in range(80):
        if len(REQUESTS) >= count:
            items = json.loads(REQUESTS[count - 1][1])['input']
            return [str(item['output']) for item in items if item.get('type') == 'function_call_output']
        time.sleep(0.25)
    fail(f'request {count} never came')


def allow(word):
    wait_for(word)
    time.sleep(0.8)  # a box takes no key at first
    tmux('send-keys', 'y')


wait_status('auto')
tmux('send-keys', 'BTab')
time.sleep(0.6)
tmux('send-keys', 'BTab')
wait_status('confirm')
tmux('send-keys', '-l', 'raise the limit')
tmux('send-keys', 'Enter')
wait_for('run this call, once')
box = '\n'.join(screen())
for want in ('main wants to change the work tree', '-     let ms = 5;', '+     let ms = 50;'):
    if want not in box:
        fail(f'the box does not show {want!r}')
if 'outside the sandbox' in box:
    fail('the box says an edit runs outside the sandbox')
if any('refused' in line for line in screen()):
    fail('a call that waits is shown as refused')
print('ok   the box shows the edit')
allow('run this call, once')
results = given(3)
if 'edited src/config.rs' not in results[-1] or 'approval' in results[-1]:
    fail(f'the model was not given what the edit returned: {results[-1]!r}')
if 'let ms = 50;' not in open(f'{KB}/src/config.rs').read():
    fail('the approved edit was not applied')
print('ok   the approved edit is applied, and the model is given its result')
allow('sleep 3')
time.sleep(1.2)
if len(REQUESTS) != 3:
    fail('the command was meant to be running still')
if any('run this call, once' in line and '❯' in line or '╰─ ↑' in line for line in screen()):
    fail('the box is drawn while the approved command runs')
if not any('\u2026' in line and 'Run' in line or 'sleep 3' in line for line in screen()):
    fail('nothing says what runs')
print('ok   the box is gone while the command runs')
# #905: a key pressed after the answer, up to the next box's first frame.
tmux('send-keys', 'y')
results = given(4)
if 'return 1' not in results[-1]:
    fail(f'the model was not given the output: {results[-1]!r}')
wait_for('echo second')
tmux('send-keys', 'BSpace')
time.sleep(1.5)
if len(REQUESTS) != 4 or not any('enter sends No' in line for line in screen()):
    fail('a key pressed after one answer answered the next box')
if not any('n no \u00b7 o other' in line for line in screen()):
    fail('the hints are not the keys of this box')
print('ok   a key after an answer never reaches the next box')
tmux('send-keys', '3')
time.sleep(0.6)
if len(REQUESTS) != 4 or not any('Other   \u2588' in line for line in screen()):
    fail('a digit on the row that takes words did not wait for them')
tmux('send-keys', '-l', 'use printf 2')
tmux('send-keys', 'Enter')
results = given(5)
if 'use printf 2' not in results[-1]:
    fail(f'the model was not given the words: {results[-1]!r}')
print('ok   a refusal carries the words typed after its digit')
wait_for('open.')
if not any('    return 1' in line.partition('\u23bf')[2] or line.endswith('      return 1') for line in screen()):
    fail('the output lost its indentation')
if any('rows above' in line for line in screen()):
    fail('a block of an answered call is still open')
print('ok   output keeps its indentation, and the transcript moves on')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
print('approve: all ok')
