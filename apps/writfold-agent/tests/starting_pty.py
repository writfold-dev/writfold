"""A session whose start takes long, through tmux (#927).

    python3 starting_pty.py path/to/writfold-agent path/to/writfold

The work tree holds gigabytes that Git does not track, and the start reads
them. The status says so, a prompt sent then stands over the input, is taken
back and sent again, and is answered once the session is up. A second session
is left while it starts. Exits 1 on the first failure.
"""
import http.server
import json
import os
import shutil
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


# 8,000 files of 900 KB that take the room of 4: links to the same bytes.
for one in range(4):
    first = f'{KB}/big/{one}/0.txt'
    put(first, 'abcdefg\n' * 115_000)
    for n in range(1, 2000):
        os.link(first, f'{KB}/big/{one}/{n}.txt')

tmux('new-session', '-d', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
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


wait_for('Starting\u2026')
wait_for('starting')
tmux('send-keys', '-l', 'say hello')
tmux('send-keys', 'Enter')
wait_for('takes it back')
tmux('send-keys', 'Up')
time.sleep(0.5)
if any('takes it back' in line for line in screen()):
    fail('the prompt was not taken back')
if REQUESTS:
    fail('the start was over too soon to test it')
print('ok   a slow start says so, and a prompt sent then waits in sight')
tmux('send-keys', 'Enter')
end = time.time() + 90
while not REQUESTS:
    if time.time() > end:
        fail('the prompt was never sent')
    time.sleep(0.1)
if 'say hello' not in str(REQUESTS[0]):
    fail('the request does not hold the prompt')
time.sleep(1)
if any('Starting' in line for line in screen()):
    fail('the session is up and still says it starts')
print('ok   it is sent when the session is up')
tmux('send-keys', '-l', '/new')
tmux('send-keys', 'Enter')
wait_for('Starting\u2026')
tmux('send-keys', 'C-c')
tmux('send-keys', 'C-c')
began = time.time()
while subprocess.run(['tmux', '-S', SOCK, 'capture-pane', '-p'], capture_output=True, text=True).stdout.find('exit=') < 0:
    if time.time() - began > 4:
        fail('leaving waits for the start')
    time.sleep(0.05)
print('ok   leaving does not wait')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
shutil.rmtree(ROOT, ignore_errors=True)
print('starting: all ok')
