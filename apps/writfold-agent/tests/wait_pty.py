"""A command that waits for an outside job, through tmux (#1489).

    python3 wait_pty.py path/to/writfold-agent path/to/writfold

The model runs a watching command with the longest time a call gets: the
screen shows the command and that it works, the model is not asked meanwhile,
and the turn goes on by itself when the job ends. The request holds the words
that tell the model to wait like this. Exits 1 on the first failure.
"""
import http.server
import json
import os
import shutil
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


# The outside job is a file that appears; the command looks for it as
# `gh pr checks --watch` looks for its checks.
JOB = os.path.join(KB, 'src', 'job.txt')
WATCH = 'until [ -e src/job.txt ]; do sleep 0.2; done; cat src/job.txt'
STREAMS = [calls('run', {'command': WATCH, 'timeout_s': 3600}), open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()]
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
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-wait --model openai; '
     'echo "exit=$?"; sleep 120')
time.sleep(1.2)



def given(count):
    """The tool results in the last request, once `count` requests came."""
    for _ in range(80):
        if len(REQUESTS) >= count:
            items = json.loads(REQUESTS[count - 1][1])['input']
            return [str(item['output']) for item in items if item.get('type') == 'function_call_output']
        time.sleep(0.25)
    fail(f'request {count} never came')


wait_for('esc esc rewind')
tmux('send-keys', '-l', 'see the job through')
tmux('send-keys', 'Enter')
wait_for('Run(until')
wait_for('Working')
time.sleep(3)
if len(REQUESTS) != 1:
    fail('the model was asked while the command waits')
if own_home.idle('\n'.join(screen())):
    fail('the turn ended while the command waits')
print('ok   the command and the work are on the screen, and no request is made')
put(JOB, 'the job passed\n')
results = given(2)
if not any('the job passed' in result for result in results):
    fail(f'the turn went on without the result: {results!r}')
print('ok   the turn goes on by itself when the job ends')
told = json.loads(REQUESTS[0][1])['instructions']
if 'nothing wakes you before the next message' not in told or '`timeout_s`' not in told:
    fail('the instructions do not say how to wait')
print('ok   the instructions say so')
own_home.kill_server(SOCK)
shutil.rmtree(ROOT, ignore_errors=True)
print('wait: all ok')
