"""Two agents ask at once, through tmux (#966, #970).

    python3 asks_pty.py path/to/writfold-agent path/to/writfold

In `confirm` mode the main agent spawns two children on the loopback
provider, and each runs a command that writes a file. The operator types
while the two are raised: the box takes none of it. The second tab is
answered first, nothing runs before Submit, and each call is decided by its
own answer. Exits 1 on the first failure.
"""

import http.server
import os
import json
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
SPAWNS = open(os.path.join(FIXTURES, 'two_spawns.sse'), 'rb').read()
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read().decode()
CALL = open(os.path.join(FIXTURES, 'call.sse')).read()
# The two spawns, each child allowed to ask for its command.
ASKING = SPAWNS.replace(b'say what you found\\"', b'say what you found\\",\\"askable\\":[\\"shell\\",\\"write\\"]')
REQUESTS = []
GO = threading.Event()
TOGETHER = threading.Barrier(2)


def saying(said):
    return TEXT.replace('is open.', said).replace('Café', '')


def calls(tool, args):
    """The recorded call, asking for `tool` with `args` in place of its read."""
    rows = []
    for event in CALL.split('\n\n'):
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


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        body = self.rfile.read(length).decode()
        REQUESTS.append(body)
        child = next((n for n in ('alpha', 'beta') if f'task-{n}' in body and '"call_alpha"' not in body), None)
        if child and 'function_call_output' not in body:
            TOGETHER.wait(timeout=30)
            GO.wait(timeout=30)
            stream = calls('run', {'command': f'echo {child} > {child}.txt', 'write': True})
        elif child:
            stream = saying(f'{child} is done').encode()
        elif 'function_call_output' in body:
            stream = saying('Both are in.').encode()
        else:
            stream = ASKING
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


tmux('new-session', '-d', '-x', '100', '-y', '40', '-c', KB, 'sh', '-c',
     f'OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} '
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-asks --model openai; '
     'echo "exit=$?"; sleep 120')
time.sleep(1.0)
tmux('send-keys', '-l', 'look at both')
tmux('send-keys', 'Enter')


def has(word):
    return any(word in line for line in screen())


def send(*names):
    for name in names:
        tmux('send-keys', name)
        time.sleep(0.6)


def command():
    """The command of the open tab: whose file it writes."""
    for line in reversed(tmux('capture-pane', '-p').splitlines()):
        for name in ('alpha', 'beta'):
            if line.startswith(f'│  $ echo {name}'):
                return name
    fail('no command on the open tab')


tmux('send-keys', 'BTab')
time.sleep(0.6)
tmux('send-keys', 'BTab')
wait_for('confirm')
tmux('send-keys', '-l', 'look at both')
tmux('send-keys', 'Enter')
for _ in range(100):
    if TOGETHER.n_waiting == 0 and len(REQUESTS) >= 3:
        break
    time.sleep(0.1)
# The operator is typing while the two requests are raised.
# The keys are sent by tmux itself, 0.1 s apart. A second without a key
# hands the keyboard to the box (#970), and what is typed then is the box's:
# a process of this script's for each letter could be that late on a busy
# machine.
typing = []
for letter in 'yes2yes1yes':
    typing += ['send-keys', '-l', letter, ';', 'run-shell', 'sleep 0.1', ';']
GO.set()
tmux(*typing[:-1])
# The box opens while they arrive, and is up when the last one has.
time.sleep(1.0)
if len(REQUESTS) != 3 or not has('2 requests') or has('answered'):
    fail('a key typed across the request answered it')
print('ok   keys typed while a box opens answer nothing')
# They went to the prompt, and with text there the box waits for ctrl+g,
# however long nobody types.
time.sleep(1.5)
if len(REQUESTS) != 3 or not has(own_home.WAITS):
    fail('the box took the keyboard over a draft')
send('C-g')
first = command()
send('Right')
second = command()
if first == second:
    fail('the two tabs show one command')
send('y', 'Enter')
if len(REQUESTS) != 3 or not has('1 of 2 answered'):
    fail('the second tab answered first is kept, not sent')
if command() != first:
    fail('the box did not move on to the request still open')
send('C-g', 'Enter')
if len(REQUESTS) != 3 or not has('2 answers are ready. Nothing has been sent.'):
    fail('nothing is sent before Submit')
print('ok   the second is answered first, and nothing runs before Submit')
send('C-g', 'Enter')
wait_for('Both are in.', tries=120)


def ran(name):
    """What the child's command returned, from its second request."""
    for body in REQUESTS:
        items = json.loads(body)['input']
        if items[0].get('content', '').startswith(f'task-{name}'):
            for item in items:
                if item.get('type') == 'function_call_output':
                    return str(item['output'])
    fail(f'{name} was never given a result')


if 'the operator refused' in ran(second) or 'the operator refused' not in ran(first):
    fail(f'{second} was allowed and {first} refused: {ran(second)!r} {ran(first)!r}')
print('ok   each call is decided by its own answer')
if not any(line.startswith('❯') and 'yes2yes1yes' in line for line in screen()):
    fail('the words typed across the request are not in the prompt')
print('ok   the typed words stayed in the prompt')
tmux('send-keys', 'C-c')
tmux('send-keys', 'C-c')
tmux('send-keys', 'C-c')
own_home.kill_server(SOCK)
print('asks: all ok')
