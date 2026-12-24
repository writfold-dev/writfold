"""The prompt's editing keys as a terminal sends them (#917), through tmux.

    python3 editing_keys.py path/to/writfold-agent path/to/writfold

Each key goes in as the bytes a terminal sends for it, in each form that is in
use, and the prompt on the screen says what it did. No model is asked.
"""
import http.server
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
    subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
    sys.exit(1)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if any(word in line for line in screen()):
            return
    fail(f'never showed: {word}')


HOME = os.path.join(ROOT, 'home')
os.makedirs(HOME)
tmux('new-session', '-d', '-x', '40', '-y', '30', '-c', KB, 'sh', '-c',
     f'HOME={HOME} OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-keys --model openai; '
     'echo "exit=$?"; sleep 120')
time.sleep(1.0)


def prompt():
    """The prompt's rows, between its two rules."""
    lines = screen()
    at = next((i for i, line in enumerate(lines) if line.startswith('❯')), None)
    if at is None:
        return []
    rows = []
    for line in lines[at:]:
        if line.startswith('─'):
            break
        rows.append(line[2:].rstrip())
    return rows


def shows(rows, what):
    for _ in range(40):
        time.sleep(0.1)
        if prompt() == rows:
            return
    fail(f'{what}: the prompt is {prompt()!r}, not {rows!r}')


def send(keys):
    """A str is typed; bytes go in as they are."""
    if isinstance(keys, str):
        tmux('send-keys', '-l', keys)
    else:
        tmux('send-keys', '-H', *[f'{byte:02x}' for byte in keys])
    time.sleep(0.15)


TEXT = 'one two.rs six'
# What is sent after TEXT, then a mark; and what the prompt shows.
CASES = [
    ('Ctrl+A', [b'\x01'], '|one two.rs six'),
    ('Home, CSI', [b'\x1b[H'], '|one two.rs six'),
    ('Home, SS3', [b'\x1bOH'], '|one two.rs six'),
    ('Home, vt', [b'\x1b[1~'], '|one two.rs six'),
    ('Ctrl+A, Ctrl+E', [b'\x01', b'\x05'], 'one two.rs six|'),
    ('Ctrl+A, End', [b'\x01', b'\x1b[F'], 'one two.rs six|'),
    ('Ctrl+A, End, vt', [b'\x01', b'\x1b[4~'], 'one two.rs six|'),
    ('Ctrl+B', [b'\x02'], 'one two.rs si|x'),
    ('Ctrl+A, Ctrl+F', [b'\x01', b'\x06'], 'o|ne two.rs six'),
    ('Alt+B', [b'\x1bb', b'\x1bb'], 'one two.|rs six'),
    ('Alt+Shift+B', [b'\x1bB'], 'one two.rs |six'),
    ('Ctrl+Left, xterm', [b'\x1b[1;5D'], 'one two.rs |six'),
    ('Ctrl+Left, short', [b'\x1b[5D'], 'one two.rs |six'),
    ('Alt+F', [b'\x01', b'\x1bf'], 'one| two.rs six'),
    ('Ctrl+Right', [b'\x01', b'\x1b[1;5C'], 'one| two.rs six'),
    ('Ctrl+W', [b'\x1bb', b'\x17'], 'one |six'),
    ('Alt+Backspace, DEL', [b'\x1bb', b'\x1b\x7f'], 'one two.|six'),
    ('Alt+Backspace, ^H', [b'\x1bb', b'\x1b\x08'], 'one two.|six'),
    ('Alt+D', [b'\x01', b'\x1bd'], '| two.rs six'),
    ('Ctrl+U', [b'\x1bb', b'\x15'], '|six'),
    ('Ctrl+K', [b'\x1bb', b'\x0b'], 'one two.rs |'),
    ('Ctrl+U, Ctrl+Y', [b'\x15', b'\x19'], 'one two.rs six|'),
    ('Ctrl+D', [b'\x01', b'\x04'], '|ne two.rs six'),
]

wait_for('❯')
for name, keys, then in CASES:
    send(TEXT)
    for one in keys:
        send(one)
    send('|')
    shows([then], name)
    send(b'\x03')
    shows([''], f'{name}: Ctrl+C clears')
print(f'ok   {len(CASES)} keys and their forms, through a terminal')

for name, newline in [('Ctrl+J', b'\x0a'), ('Alt+Enter', b'\x1b\r'), ('\\ Enter', b'\\\r')]:
    send('up')
    send(newline)
    send('down')
    shows(['up', 'down'], name)
    send(b'\x03')
    shows([''], f'{name}: Ctrl+C clears')
print('ok   three ways to a new line')

send('open the notes and then start a new session with them')
shows(['open the notes and then start a new', 'session with them'], 'the wrap')
send(b'\x01')
send('|')
shows(['|open the notes and then start a new', 'session with them'], 'Ctrl+A on a wrapped line')
if REQUESTS:
    fail('a model was asked')
print('ok   a long line wraps at a word, and Ctrl+A goes to its start')
send(b'\x03')
send(b'\x04')
wait_for('exit=')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
print('editing_keys: all ok')
