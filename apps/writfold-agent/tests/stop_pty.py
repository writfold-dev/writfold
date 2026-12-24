"""Esc while a call works, through tmux (#871).

    python3 stop_pty.py path/to/writfold-agent path/to/writfold

The model searches a very large folder outside Git: the call says how long it
has run, and Esc gives the prompt back within about a second.
Exits 1 on the first failure.
"""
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
KB = os.path.join(ROOT, 'kb')
# Where the session works: a folder that is no Git repository.
WORK = os.path.join(ROOT, 'work')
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


SEARCH = {'pattern': 'a[^b]{3}zq', 'regex': True}
STREAMS = [calls('search', SEARCH), open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()]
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


# 40,000 files of 900 KB that take the room of 20: links to the same bytes.
for one in range(20):
    first = f'{WORK}/big/{one}/0.txt'
    put(first, 'abcdefg\n' * 115_000)
    for n in range(1, 2000):
        os.link(first, f'{WORK}/big/{one}/{n}.txt')

tmux('new-session', '-d', '-x', '110', '-y', '40', '-c', WORK, 'sh', '-c',
     f'OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-stop --model openai; '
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
# The prompt takes keys once a mode change is seen.
tmux('send-keys', 'BTab')
time.sleep(0.6)
tmux('send-keys', 'BTab')
wait_status('confirm')
tmux('send-keys', 'BTab')
wait_status('auto')
tmux('send-keys', '-l', 'look for it')
tmux('send-keys', 'Enter')
wait_for('Search(')
wait_for('running \u00b7 ')
print('ok   a call that takes long says how long it has run')
tmux('send-keys', 'Escape')
began = time.time()
while not any('interrupted' in line or 'stopped by' in line for line in screen()):
    if time.time() - began > 10:
        fail('Esc did not stop the search')
    time.sleep(0.05)
took = time.time() - began
if took > 2:
    fail(f'Esc took {took:.1f} s')
time.sleep(0.5)
if 'idle' not in '\n'.join(screen()) and 'interrupt' in '\n'.join(screen()[-3:]):
    fail('the turn goes on after Esc')
tmux('send-keys', '-l', 'and now')
time.sleep(0.5)
if not any('and now' in line for line in screen()):
    fail('the prompt does not take text')
if len(REQUESTS) != 1:
    fail('the model was asked again after Esc')
print(f'ok   Esc gives the prompt back ({took:.1f} s)')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
shutil.rmtree(ROOT, ignore_errors=True)
print('stop: all ok')
