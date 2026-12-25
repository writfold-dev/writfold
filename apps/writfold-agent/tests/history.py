"""Prompt history in real sessions (#454), through tmux.

    python3 history.py path/to/writfold-agent path/to/writfold

Two prompts and one that holds a key are sent in a first session, which
ends. A second session recalls the two with Up (newest first) and comes back
with Down. The history file is private, and the key is not in it.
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


HOME = os.path.join(ROOT, 'home')
os.makedirs(HOME)
HISTORY = os.path.join(HOME, '.config/writfold/history')


def start(session):
    tmux('new-session', '-d', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
         f'HOME={HOME} OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
         f'"{AGENT}" --kb "{KB}" --run {RUN} --session {session} --model openai; '
         'echo "exit=$?"; sleep 120')
    wait_for('❯')


def say(words, answers):
    tmux('send-keys', '-l', words)
    tmux('send-keys', 'Enter')
    for _ in range(80):
        time.sleep(0.25)
        if len(REQUESTS) >= answers and any('Café is open.' in line for line in screen()):
            break
    time.sleep(0.5)


def prompt_line():
    return next((line for line in screen() if line.startswith('❯')), '')


def leave():
    tmux('send-keys', 'C-c')
    tmux('send-keys', 'C-c')
    wait_for('exit=')
    own_home.kill_server(SOCK)
    time.sleep(0.5)


start('s-h1')
say('alpha question', 1)
say('beta question', 2)
say(f'my key is {KEY}', 3)
leave()
mode = os.stat(HISTORY).st_mode & 0o777
if mode != 0o600:
    fail(f'the history file is {oct(mode)}, not 0600')
text = open(HISTORY).read()
if 'alpha question' not in text or 'beta question' not in text:
    fail('the prompts are not in the history file')
if KEY in text or 'sk-' in text:
    fail('a key reached the history file')
print('ok   a private history file holds the prompts and no key')

def recalls(key, ok, what):
    """`key` brings the prompt to where `ok` holds of it."""
    tmux('send-keys', key)
    for _ in range(60):
        time.sleep(0.25)
        if ok(prompt_line()):
            return
    fail(f'{what}: {prompt_line()!r}')


start('s-h2')
recalls('Up', lambda line: 'beta question' in line, 'Up did not recall the newest prompt')
recalls('Up', lambda line: 'alpha question' in line, 'a second Up did not recall the one before')
recalls('Down', lambda line: 'beta question' in line, 'Down did not come back')
recalls('Down', lambda line: 'question' not in line,
        'Down past the newest did not restore the empty prompt')
print('ok   a new session recalls the prompts with Up and Down')
leave()
print('history: all ok')
