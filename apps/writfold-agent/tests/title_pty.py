"""The terminal's title says whose move it is (#1589), through tmux.

    python3 title_pty.py path/to/writfold-agent

The title is `<folder> · working` while a turn runs, `asking` in a box and
`idle` after the answer; typing and the pager change it not; leaving gives
back the title that was there, at a quit and at SIGTERM. A run with no terminal interface writes no
title and rings no bell. Exits 1 on the first failure.
"""
import http.server
import json
import os
import pty
import signal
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
# What the next request is answered with, and what it waits for.
ANSWERS = []


def run_call():
    """The recorded call, asking to run a command that writes."""
    args = json.dumps({'command': 'echo never', 'write': True})
    rows = []
    for event in open(os.path.join(FIXTURES, 'call.sse')).read().split('\n\n'):
        head, _, data = event.partition('data: ')
        if not data or 'function_call_arguments.delta' in event:
            continue
        data = json.loads(data)
        if 'arguments' in data:
            data['arguments'] = args
        if data.get('item', {}).get('type') == 'function_call':
            data['item']['name'] = 'run'
            if data['item']['arguments']:
                data['item']['arguments'] = args
        rows.append(f'{head}data: {json.dumps(data)}\n\n')
    return ''.join(rows).encode()


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        self.rfile.read(int(self.headers.get('Content-Length', '0')))
        stream, gate = ANSWERS.pop(0) if ANSWERS else (TEXT, None)
        if gate is not None:
            gate.wait(60)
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


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def title():
    return tmux('display-message', '-p', '-t', 'u', '#{pane_title}').rstrip('\n')


def screen():
    return tmux('capture-pane', '-p', '-t', 'u')


def until(ok, what):
    end = time.monotonic() + 30
    while not ok():
        if time.monotonic() > end:
            print(f'FAIL: {what}: title {title()!r}')
            print(screen())
            own_home.kill_server(SOCK)
            sys.exit(1)
        time.sleep(0.05)
    print('ok  ', what)


tmux('new-session', '-d', '-s', 'u', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
     "printf '\\033]2;first title\\007'; "
     f'"{AGENT}" --kb "{KB}" --session s-title --model openai; echo "exit=$?"; sleep 120')
until(lambda: title() == 'harbor · idle', 'a session at its prompt is idle')
# Where every call that writes is asked.
tmux('send-keys', '-t', 'u', '-l', '/mode confirm')
tmux('send-keys', '-t', 'u', 'Enter')
until(lambda: 'confirm' in screen(), 'the mode asks')
first, second = threading.Event(), threading.Event()
ANSWERS.extend([(run_call(), first), (TEXT, second)])
tmux('send-keys', '-t', 'u', '-l', 'write it')
until(lambda: 'write it' in screen(), 'the prompt holds the line')
until(lambda: title() == 'harbor · idle', 'typing changes no title')
tmux('send-keys', '-t', 'u', 'Enter')
until(lambda: title() == 'harbor · working', 'a turn at work')
first.set()
until(lambda: title() == 'harbor · asking', 'a box waits')
tmux('send-keys', '-t', 'u', 'C-o')
until(lambda: 'echo never' in screen(), 'the pager shows the request')
until(lambda: title() == 'harbor · asking', 'the pager changes no title')
tmux('send-keys', '-t', 'u', 'q')
second.set()
# No, and send it.
time.sleep(1.5)
for key in ['Escape']:
    tmux('send-keys', '-t', 'u', key)
until(lambda: title() == 'harbor · idle', 'after the answer')
tmux('send-keys', '-t', 'u', 'C-c')
tmux('send-keys', '-t', 'u', 'C-c')
until(lambda: 'exit=0' in screen(), 'it leaves')
until(lambda: title() == 'first title', 'the first title is back')
own_home.kill_server(SOCK)

# Ended from outside: the title comes back that way too.
tmux('new-session', '-d', '-s', 'u', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
     "printf '\\033]2;first title\\007'; "
     f'"{AGENT}" --kb "{KB}" --session s-ended --model openai; echo "exit=$?"; sleep 120')
until(lambda: title() == 'harbor \u00b7 idle', 'another session is at its prompt')
shell = tmux('display-message', '-p', '-t', 'u', '#{pane_pid}').strip()
# This test's own agent: the one child of its own pane.
agent = subprocess.check_output(['pgrep', '-P', shell], text=True).split()[0]
os.kill(int(agent), signal.SIGTERM)
until(lambda: 'exit=' in screen(), 'SIGTERM ends it')
until(lambda: title() == 'first title', 'and the first title is back')
own_home.kill_server(SOCK)

# With no terminal interface, in a terminal all the same: nothing is written.
pid, fd = pty.fork()
if pid == 0:
    os.chdir(KB)
    os.execv(AGENT, [AGENT, '--kb', KB, '--session', 's-once', '--model', 'openai',
                     '--prompt', 'how is the door'])
seen = b''
while True:
    try:
        chunk = os.read(fd, 65536)
    except OSError:
        break
    if not chunk:
        break
    seen += chunk
status = os.waitpid(pid, 0)[1]
if status != 0 or b'\x07' in seen or b'\x1b]' in seen:
    print('FAIL: --prompt', status, repr(seen[-600:]))
    sys.exit(1)
print('ok   --prompt writes no title and no bell')
