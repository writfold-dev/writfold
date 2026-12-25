"""Rewind in a real session (#454): Esc twice on an empty prompt, through tmux.

    python3 rewind.py path/to/writfold-agent path/to/writfold

Two prompts get two answers; Esc Esc lists them, Up and Enter go back to
before the first and put its words in the editor; the edited prompt is sent
and the provider's request holds neither the dropped prompt nor its answer;
the journal records the rewind. Exits 1 on the first failure.
"""
import http.server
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
STREAMS = [open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()]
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


tmux('new-session', '-d', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
     f'OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-rewind --model openai; '
     'echo "exit=$?"; sleep 120')
# Keys sent before the session reads them arrive as one paste, and its Enter
# is then a line break: wait for the screen, however long the start takes.
wait_for('gpt-6.3-astra')


def say(words, answers):
    tmux('send-keys', '-l', words)
    tmux('send-keys', 'Enter')
    for _ in range(80):
        time.sleep(0.25)
        if len(REQUESTS) >= answers and any('Café is open.' in line for line in screen()):
            break
    time.sleep(0.5)


say('first question', 1)
say('second question', 2)
if len(REQUESTS) != 2:
    fail(f'expected 2 requests, saw {len(REQUESTS)}')
if 'esc esc rewind' not in '\n'.join(screen()):
    fail('the footer does not say how to rewind')
print('ok   the footer names esc esc')
tmux('send-keys', 'Escape')
time.sleep(0.4)
tmux('send-keys', 'Escape')
wait_for('rewind to before a prompt')
text = '\n'.join(screen())
if '1  first question' not in text or '2  second question' not in text:
    fail('the list does not hold both prompts')
print('ok   Esc Esc lists the prompts')
tmux('send-keys', 'Up')
time.sleep(0.4)
tmux('send-keys', 'Enter')
wait_for('rewound: the conversation is back before prompt 1')
time.sleep(0.5)
if not any('first question' in line and line.startswith('❯') for line in screen()):
    fail('the prompt is not back in the editor')
print('ok   Enter goes back and puts the prompt in the editor')
tmux('send-keys', '-l', ' (edited)')
tmux('send-keys', 'Enter')
for _ in range(80):
    time.sleep(0.25)
    if len(REQUESTS) >= 3:
        break
if len(REQUESTS) != 3:
    fail(f'expected 3 requests, saw {len(REQUESTS)}')
sent = REQUESTS[2][1]
if 'first question (edited)' not in sent:
    fail('the edited prompt was not sent')
if 'second question' in sent or 'Café is open.' in sent:
    fail('the dropped prompt or its answer is still in the request')
print('ok   the request holds the edited prompt and nothing after the one rewound to')
tmux('send-keys', 'C-c')
tmux('send-keys', 'C-c')
wait_for('exit=')
journal = open(f'{KB}/.git/writfold/journal/session-s-rewind.jsonl').read()
for word in ('"rewind":', '"rewound":'):
    if word not in journal:
        fail(f'the journal has no {word}')
print('ok   the journal records the rewind')
own_home.kill_server(SOCK)
print('rewind: all ok')
