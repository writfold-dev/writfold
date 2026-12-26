"""A long paste reaches the model whole, through tmux.

    python3 long_paste.py path/to/writfold-agent path/to/writfold

A log of 180 lines is pasted, stands as one word, is typed round and
unfolded, and is sent with every byte after two resizes; a paste that
begins with `/quit` is sent, not run, also when recalled; tabs and an ESC reach the model as
they came and are drawn as text; a NUL is refused; a paste near the limit
leaves the prompt usable; one past it is refused and said, and the draft
stands, at 100 and at 60 columns.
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
tmux('new-session', '-d', '-x', '100', '-y', '30', '-c', KB, 'sh', '-c',
     f'HOME={HOME} OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-paste --model openai; '
     'echo "exit=$?"; sleep 120')
time.sleep(1.0)


def paste(text):
    path = os.path.join(ROOT, 'paste.txt')
    with open(path, 'w') as out:
        out.write(text)
    tmux('load-buffer', path)
    tmux('paste-buffer', '-p', '-r')


def marked(text):
    """Paste `text` byte for byte: tmux's own paste writes an ESC as `^[`."""
    wire = b'\x1b[200~' + text.encode() + b'\x1b[201~'
    tmux('send-keys', '-H', *[f'{byte:02x}' for byte in wire])


def typed(word, within):
    """Type `word` and give the seconds until the prompt shows it."""
    began = time.monotonic()
    tmux('send-keys', '-l', word)
    while time.monotonic() - began < within:
        if any(word in line for line in screen()):
            return time.monotonic() - began
        time.sleep(0.01)
    return fail(f'{word} was not shown within {within} s')


def sent():
    before = len(REQUESTS)
    tmux('send-keys', 'Enter')
    for _ in range(80):
        time.sleep(0.25)
        if len(REQUESTS) > before:
            return REQUESTS[-1][1]
    return fail('nothing was sent')


def said(body):
    """The text of the last prompt in a request."""
    for item in reversed(json.loads(body)['input']):
        if item.get('role') == 'user':
            parts = item['content']
            return parts if isinstance(parts, str) else ''.join(p.get('text', '') for p in parts)
    return ''


wait_for('esc esc rewind')
LOG = ''.join(f'2026-12-25 09:14:{n % 60:02} INFO  loader: batch {n} of 180, twelve files, one transaction\n'
              for n in range(1, 181))
assert len(LOG) > 8192
paste(LOG)
wait_for('paste 1 · 180 lines')
wait_for('✓ pasted 180 lines')
typed('AFTERLOG', 10)
if any('loader: batch' in line for line in screen()):
    fail('the folded log shows its lines')
# Back over the word in one step, onto it, and out the other side.
tmux('send-keys', *['Left'] * 9)
wait_for('tab unfold')
tmux('send-keys', 'Tab')
wait_for('tab fold')
wait_for('loader: batch')
tmux('send-keys', 'Tab')
wait_for('paste 1 · 180 lines')
tmux('send-keys', 'C-a')
typed('BEFORELOG', 5)
for width in ('40', '100'):
    tmux('resize-window', '-x', width, '-y', '30')
    wait_for('paste 1')
if 'BEFORELOG' + LOG + 'AFTERLOG' not in said(sent()):
    fail('the log did not reach the model whole')
print(f'ok   a log of 180 lines, {len(LOG)} bytes, is one word and is sent whole')
time.sleep(1.5)

# A paste that begins as a command does is a prompt: the provider gets it.
QUIT = '/quit' + '\nnot a command' * 7
paste(QUIT)
wait_for('paste 2 · 8 lines')
if QUIT not in said(sent()) or any('exit=0' in line for line in screen()):
    fail('a pasted /quit was run as a command')
print('ok   a paste that begins with /quit is sent as a prompt')
time.sleep(1.5)
# Recalled, it is the same prompt and still no command.
before = len(REQUESTS)
tmux('send-keys', 'Up')
time.sleep(1)
tmux('send-keys', 'Enter')
for _ in range(100):
    if len(REQUESTS) > before:
        break
    time.sleep(0.1)
if len(REQUESTS) <= before or QUIT not in said(REQUESTS[-1][1]) or any('exit=0' in line for line in screen()):
    fail('a recalled /quit was run as a command')
print('ok   recalled, it is sent as a prompt again')
time.sleep(1.5)

RAW = '\tif x:\n\t\tfail \x1b[31mred\x1b[0m\x07 \u202eend\n'
marked(RAW)
wait_for('! 4 control')
if not any('\\x1b[31mred\\x1b[0m\\x07' in line for line in screen()):
    fail('the escapes are not drawn as text')
if any('\x1b' in line for line in screen()):
    fail('an escape reached the screen')
typed('AFTERRAW', 10)
if RAW + 'AFTERRAW' not in said(sent()):
    fail(f'tabs and escapes did not reach the model: {said(REQUESTS[-1][1])!r}')
print('ok   tabs, ESC and a direction override reach the model and are drawn as text')
time.sleep(1.5)

marked('before\0after')
wait_for('not pasted: it is not text')
typed('NOTHING', 5)
if any('before' in line and 'NOTHING' in line for line in screen()):
    fail('a part of a refused paste went in')
tmux('send-keys', 'C-c')
print('ok   a paste with a NUL is refused and said')

BIG = ''.join(f'{n:06} a line of a very long paste that nobody wants to read in the prompt\n' for n in range(3300))
paste(BIG)
typed('FIRSTWORD', 15)
slow = max(typed(f'W{n}ORD', 5) for n in range(6))
print(f'ok   with {len(BIG) // 1024} KiB in the prompt a word shows after {slow * 1000:.0f} ms at most')
if slow > 1:
    fail('typing beside a long paste is slow')
paste(BIG)
wait_for('not pasted:')
wait_for('put it in a file and name it with @')
tmux('resize-window', '-x', '60', '-y', '30')
wait_for('file and name it with @')
for part in ('✗ not pasted:', 'a prompt holds 256 KB', 'name it with @'):
    if not any(part in line for line in screen()):
        fail(f'at 60 columns the refusal lost {part!r}')
tmux('resize-window', '-x', '100', '-y', '30')
typed('STILLHERE', 5)
if BIG not in said(sent()) or 'STILLHERE' not in said(REQUESTS[-1][1]):
    fail('the draft did not stand')
print('ok   a paste that does not fit is said, and the draft stands')
own_home.kill_server(SOCK)
