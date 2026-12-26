"""A message typed into a running turn opens no turn in the count (#1586).

    python3 count_pty.py path/to/writfold-agent

Through tmux, a loopback provider holds the first response while a second
message is typed. `sessions count` then has one turn, answered, and no end
not recorded. Exits 1 on the first failure.
"""
import http.server
import json
import os
import subprocess
import sys
import threading
import time

import own_home

AGENT = own_home.binary(1)
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = own_home.folder()
KB = os.path.join(ROOT, 'harbor')
SOCK = os.path.join(ROOT, 's.sock')
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
GATE = threading.Event()
ASKED = []


def read_call():
    """The recorded call, asking to read a file."""
    args = json.dumps({'path': 'a.txt'})
    rows = []
    for event in open(os.path.join(FIXTURES, 'call.sse')).read().split('\n\n'):
        head, _, data = event.partition('data: ')
        if not data or 'function_call_arguments.delta' in event:
            continue
        data = json.loads(data)
        if 'arguments' in data:
            data['arguments'] = args
        if data.get('item', {}).get('type') == 'function_call':
            data['item']['name'] = 'read'
            if data['item']['arguments']:
                data['item']['arguments'] = args
        rows.append(f'{head}data: {json.dumps(data)}\n\n')
    return ''.join(rows).encode()


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        self.rfile.read(int(self.headers.get('Content-Length', '0')))
        first = not ASKED
        ASKED.append(True)
        if first:
            GATE.wait(60)
        stream = read_call() if first else TEXT
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(stream)))
        self.end_headers()
        self.wfile.write(stream)

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
os.environ.update(OPENAI_API_KEY=KEY, TERM='xterm-256color',
                  OPENAI_BASE_URL=f'http://127.0.0.1:{server.server_address[1]}')
os.makedirs(os.path.join(KB, 'inventory', 'assets'))
subprocess.run(['git', '-C', KB, 'init', '-q'], check=True)
open(os.path.join(KB, 'a.txt'), 'w').write('alpha\n')


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-S', '-', '-t', 'u')


def until(ok, what):
    end = time.monotonic() + 30
    while not ok():
        if time.monotonic() > end:
            print(f'FAIL: {what}')
            print(screen())
            own_home.kill_server(SOCK)
            sys.exit(1)
        time.sleep(0.05)
    print('ok  ', what)


def send(text):
    tmux('send-keys', '-t', 'u', '-l', text)
    tmux('send-keys', '-t', 'u', 'Enter')


tmux('new-session', '-d', '-s', 'u', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
     f'"{AGENT}" --kb "{KB}" --session s-mid --model openai; echo "exit=$?"; sleep 120')
until(lambda: 'for commands' in screen(), 'the session is up')
send('look at it')
until(lambda: ASKED, 'the first request is out')
send('and also the other')
until(lambda: 'and also the other' in screen(), 'the second message waits')
time.sleep(0.5)
GATE.set()
until(lambda: len(ASKED) >= 2 and 'esc interrupt' not in screen(), 'the turn ends')
tmux('send-keys', '-t', 'u', 'C-c')
tmux('send-keys', '-t', 'u', 'C-c')
until(lambda: 'exit=0' in screen(), 'it leaves')
own_home.kill_server(SOCK)

told = subprocess.check_output([AGENT, 'sessions', 'count', '--kb', KB, '--json'],
                               cwd=KB, text=True)
counted = json.loads(told)
ends = counted['turn_ends']
if (counted['turns'], ends['answered'], ends['not_recorded']) != (1, 1, 0):
    print('FAIL: the count', told)
    sys.exit(1)
print('ok   one turn, answered, and no end not recorded')
