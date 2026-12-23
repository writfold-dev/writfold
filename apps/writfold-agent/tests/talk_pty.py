"""Talking to the agent while it works (#871, #872, #874), through tmux.

    python3 talk_pty.py path/to/writfold-agent path/to/writfold

Against a server on this machine that answers when it is told to: the line
over the prompt moves and counts the time; a message typed during a turn is
shown as queued and is in that turn's next request, after the call's result;
Esc gives a queued one back to the editor and sends nothing; so does Up; a
turn that ends with a message queued goes on with it; leaving during a turn
does not wait for it. Exits 1 on the first failure.
"""
import http.server
import json
import os
import subprocess
import sys
import tempfile
import threading
import time

# These look at the shell's scrollback; the full screen is full_pty.py's.
os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = os.path.abspath(sys.argv[1])
WRITFOLD = os.path.abspath(sys.argv[2])
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = tempfile.mkdtemp()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'r').read()
REQUESTS = []


CALL = open(os.path.join(FIXTURES, 'call.sse'), 'r').read()
GO = threading.Semaphore(0)
KIND = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append((self.headers.get('Authorization'), self.rfile.read(length).decode()))
        kind = KIND.pop(0)
        GO.acquire(timeout=30)
        stream = kind.encode()
        try:
            self.send_response(200)
            self.send_header('Content-Type', 'text/event-stream')
            self.send_header('Content-Length', str(len(stream)))
            self.end_headers()
            self.wfile.write(stream)
        except OSError:
            pass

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
run('git', 'init', '-q', '-b', 'fix/limit')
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
    subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
    sys.exit(1)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if any(word in line for line in screen()):
            return
    fail(f'never showed: {word}')



JOURNALS = f'{KB}/.git/writfold/journal'


def command(extra):
    return (f'HOME={ROOT}/home OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
            f'"{AGENT}" --kb "{KB}" {extra}')


def start(name, extra):
    tmux('new-session', '-d', '-s', name, '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
         command(extra) + '; echo "exit=$?"; sleep 120')


def pane(name):
    return tmux('capture-pane', '-p', '-S', '-200', '-t', name)


def until(name, word, tries=60):
    for _ in range(tries):
        if word in pane(name):
            return
        time.sleep(0.25)
    print(pane(name))
    fail(f'{name} never showed: {word}')


def bar(name):
    """The status box's place and facts, as they are now."""
    rows = pane(name).splitlines()
    return ' '.join(next((row for row in reversed(rows) if row.startswith(edge)), '') for edge in ('╭─', '│  '))


def until_bar(name, word):
    for _ in range(60):
        if word in bar(name):
            return
        time.sleep(0.25)
    print(pane(name))
    fail(f'{name}: the status box never said {word}')


def line(name, words):
    tmux('send-keys', '-t', name, '-l', words)
    time.sleep(0.4)
    tmux('send-keys', '-t', name, 'Enter')


def asked(count):
    for _ in range(60):
        if len(REQUESTS) >= count:
            return json.loads(REQUESTS[count - 1][1])['input']
        time.sleep(0.25)
    fail(f'request {count} was never sent')


def without(name, word, tries=40):
    for _ in range(tries):
        if word not in pane(name):
            return
        time.sleep(0.25)
    fail(f'{name} still shows: {word}')


def idle(name):
    """The turn is over: its line is gone."""
    without(name, '… (')


def words(items):
    return [part['text'] if isinstance(part, dict) else part
            for item in items if item.get('role') == 'user'
            for part in (item['content'] if isinstance(item['content'], list) else [item['content']])]


start('one', f'--run {RUN} --session s-talk')
until_bar('one', 's-talk')
KIND += [CALL, TEXT]
line('one', 'First.')
until('one', 'Thinking… (')
until('one', 'Tip: ')
seen = set()
for _ in range(12):
    seen |= {row.split('Thinking')[0].strip() for row in pane('one').splitlines() if 'Thinking… (' in row}
    time.sleep(0.15)
if len(seen) < 3:
    fail(f'the glyph does not move: {seen}')
until('one', 'Thinking… (3s')
print('ok   the line over the prompt moves and counts the time')
line('one', 'Second, while you work.')
until('one', 'queued: sent with the next request')
if len(REQUESTS) != 1:
    fail('a queued message sent a request of its own')
GO.release()
items = asked(2)
kinds = [item.get('type') for item in items]
if kinds.index('function_call_output') > max(
        at for at, item in enumerate(items) if 'Second, while you work.' in json.dumps(item)):
    fail(f'the message must follow the result: {kinds}')
without('one', 'queued: sent')
if pane('one').count('❯ Second, while you work.') != 1:
    fail('the message stands once in the transcript')
print('ok   a message typed during a turn goes with its next request, after the result')
GO.release()
until('one', 'Worked for ')
idle('one')
if '1 call' not in pane('one') or '↓ ' not in pane('one'):
    fail('the closing line says the calls and the tokens')
print('ok   a closed turn says its time, calls and tokens')

KIND += [TEXT, TEXT]
line('one', 'Third.')
asked(3)
line('one', 'Fourth, not yet.')
until('one', 'queued: sent')
tmux('send-keys', '-t', 'one', 'Escape')
without('one', 'queued: sent')
idle('one')
if '❯ Fourth, not yet.' not in pane('one') or len(REQUESTS) != 3:
    fail('esc gives the message back and sends nothing')
GO.release()
time.sleep(1)
if len(REQUESTS) != 3:
    fail('something ran after a stop')
tmux('send-keys', '-t', 'one', 'Enter')
if 'Fourth, not yet.' not in json.dumps(asked(4)):
    fail('the text given back is what enter sends')
print('ok   esc gives it back, and nothing runs until enter')

line('one', 'Fifth.')
until('one', 'queued: sent')
tmux('send-keys', '-t', 'one', 'Up')
without('one', 'queued: sent')
if '❯ Fifth.' not in pane('one'):
    fail('up puts the message back in the prompt')
print('ok   up takes it back')
KIND.append(TEXT)
tmux('send-keys', '-t', 'one', 'Enter')
until('one', 'queued: sent')
GO.release()
if 'Fifth.' not in json.dumps(asked(5)):
    fail('a turn that ends with a message queued goes on with it')
print('ok   a turn that ends first goes on with what waits')
tmux('send-keys', '-t', 'one', 'C-d')
until('one', 'exit=', 12)
print('ok   leaving during a turn does not wait for it')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
