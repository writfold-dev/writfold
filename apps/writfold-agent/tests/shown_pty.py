"""`read` and `search` in a folder the session shows read-only (#1316), in tmux.

    python3 shown_pty.py path/to/writfold-agent path/to/writfold

One box shows the folder for the session. A file of it is then read and
searched with no further question and with the same receipt as in the tree,
also after the session is resumed; a link in it that leads out of it asks
again. Exits 1 on the first failure.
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
ROOT = os.path.realpath(own_home.folder())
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


OTHER = os.path.join(ROOT, 'other')
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
RANGED = calls('read', {'path': OTHER + '/src/a.txt', 'range': 'L2-L2'})
STREAMS = [calls('run', {'command': 'true', 'read': [OTHER], 'why': 'look'}), RANGED,
           calls('search', {'pattern': 'needle', 'path': OTHER}),
           calls('search', {'paths': '*', 'path': OTHER}),
           calls('read', {'path': OTHER + '/out'}), TEXT,
           # The same session, resumed.
           RANGED, TEXT]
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
    own_home.kill_server(SOCK)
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


def start(words):
    own_home.kill_server(SOCK)
    tmux('new-session', '-d', '-x', '110', '-y', '50', '-c', KB, 'sh', '-c',
         f'OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
         f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-shown --model openai; '
         'echo "exit=$?"; sleep 120')
    wait_for('ctrl+o' if words == 'again' else 'for commands')
    time.sleep(1.2)
    tmux('send-keys', '-l', words)
    tmux('send-keys', 'Enter')


def given(count):
    """The tool results in the last request, once `count` requests came."""
    for _ in range(80):
        if len(REQUESTS) >= count:
            items = json.loads(REQUESTS[count - 1][1])['input']
            return [str(item['output']) for item in items if item.get('type') == 'function_call_output']
        time.sleep(0.25)
    fail(f'request {count} never came')


put(f'{OTHER}/src/a.txt', 'one\nneedle two\nthree\n')
put(f'{ROOT}/secret/s', 'hidden\n')
os.symlink(f'{ROOT}/secret/s', f'{OTHER}/out')
start('look')
wait_for('These folders')
own_home.box_takes_keys(screen)
tmux('send-keys', '4')
tmux('send-keys', 'y')
# The link leads out of the folder, so it is asked about.
wait_for('wants to')
results = given(5)
if len(REQUESTS) != 5:
    fail('the link that leads out of the shown folder was followed with no question')
box = '\n'.join(screen())
if f'{ROOT}/secret' not in box:
    fail('the box does not name the folder the link leads to')
for result, wanted in zip(results[1:], (
        ('2\u2502needle two', 'coverage=partial left=2', f'{OTHER}/src/a.txt@worktree#L2-L2', 'record=ledger:s-shown#'),
        (f'{OTHER}/src/a.txt#L2: needle two', 'record=ledger:s-shown#'),
        (f'{OTHER}/src/a.txt', '1 of 1 paths shown'))):
    for want in wanted:
        if want not in result:
            fail(f'{want!r} is not in {result!r}')
print('ok   a shown folder is read, with a range, and searched, with no further question')
own_home.box_takes_keys(screen)
tmux('send-keys', 'n')
results = given(6)
if 'hidden' in results[-1]:
    fail(f'a file outside the shown folder was given: {results[-1]!r}')
print('ok   a link that leads out of the folder asks again')
wait_for('open.')
start('again')
results = given(8)
if len(REQUESTS) != 8 or '2\u2502needle two' not in results[-1]:
    fail(f'the resumed session did not read the shown folder: {results[-1]!r}')
print('ok   the folder is still shown when the session is resumed')
own_home.kill_server(SOCK)
