"""A prompt with a tab, an ESC and a direction mark is drawn safe everywhere
it is shown again: on its row, in the queue, the pager, the rewind list and
`/resume`.

    python3 raw_views.py path/to/writfold-agent path/to/writfold

`own_home` sets WRITFOLD_NET_LOG: a row the painter's net had to change
fails the script, whichever view drew it.
"""
import http.server
import json
import os
import subprocess
import sys
import tempfile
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
ROOT = tempfile.mkdtemp()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
STREAMS = [open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()]
REQUESTS = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append((self.headers.get('Authorization'), self.rfile.read(length).decode()))
        stream = STREAMS[min(len(REQUESTS), len(STREAMS)) - 1]
        # The second turn lasts, so that a message waits behind it.
        if len(REQUESTS) == 2:
            time.sleep(8)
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
    return tmux('capture-pane', '-p').splitlines()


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


def start(session):
    own_home.kill_server(SOCK)
    tmux('new-session', '-d', '-x', '100', '-y', '30', '-c', KB, 'sh', '-c',
         f'HOME={HOME} OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
         f'"{AGENT}" --kb "{KB}" --run {RUN} --session {session} --model openai; '
         'echo "exit=$?"; sleep 120')
    wait_for('esc esc rewind')


def marked(text):
    """Paste `text` byte for byte: tmux's own paste writes an ESC as `^[`."""
    wire = b'\x1b[200~' + text.encode() + b'\x1b[201~'
    tmux('send-keys', '-H', *[f'{byte:02x}' for byte in wire])


def shows(what, word):
    wait_for(word)
    if any('\x1b' in line or '\u202e' in line for line in screen()):
        fail(f'{what}: the screen holds what a terminal acts on')
    print(f'ok   {what} draws it as text')


def prompt(word):
    marked(f'{word}\tthen \x1b[31mred \u202eend')
    wait_for(word)
    tmux('send-keys', 'Enter')


start('s-one')
prompt('FIRSTASK')
shows('the sent row', '\\x1b[31mred')
time.sleep(2.0)
prompt('SECONDASK')
time.sleep(1.0)
prompt('QUEUEDASK')
shows('a queued message', 'QUEUEDASK')
time.sleep(12.0)
tmux('send-keys', 'C-o')
shows('the pager', '\\x1b[31mred')
tmux('send-keys', 'Escape')
time.sleep(0.5)
tmux('send-keys', 'Escape')
time.sleep(0.3)
tmux('send-keys', 'Escape')
shows('the rewind list', 'edit from there')
tmux('send-keys', 'Escape')
time.sleep(0.5)
tmux('send-keys', 'C-c')
time.sleep(0.3)
tmux('send-keys', 'C-c')
wait_for('exit=0')
start('s-two')
tmux('send-keys', '-l', '/resume ')
shows('/resume', 'FIRSTASK')
own_home.kill_server(SOCK)
