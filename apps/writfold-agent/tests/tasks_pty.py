"""Commands left running, through tmux (#989, #950).

    python3 tasks_pty.py path/to/writfold-agent path/to/writfold

The model starts a server and goes on working; the server dies while the
session is idle and the note wakes the model, which starts two more. One is
opened from its row and stopped there, which wakes nothing: its note goes
with the next prompt. The session is closed with the other running; nothing
of any is left. Skips while tasks are switched off. Exits 1 on the first
failure.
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


TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
# Lengths of sleep nothing else on the machine has, to find a process by.
DIES, STOPPED, LEFT = '7', '7311', '7312'


def server_command(name, seconds, end):
    return f"sh -c 'echo {name} is up; sleep {seconds}; {end}'"


def start(name, seconds, end='true'):
    return calls('run', {'command': server_command(name, seconds, end), 'background': True})


# By the request's number; every later one is answered in words.
STREAMS = {
    1: start('first', DIES, 'echo boom; exit 3'),
    2: calls('read', {'path': 'src/config.rs'}),
    4: start('second', STOPPED),
    5: start('third', LEFT),
}
REQUESTS = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append(self.rfile.read(length).decode())
        stream = STREAMS.get(len(REQUESTS), TEXT)
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(stream)))
        self.end_headers()
        if len(REQUESTS) == 7:
            # A reply that stops half way: leaving must not wait for it.
            self.wfile.write(stream[:len(stream) // 2])
            self.wfile.flush()
            time.sleep(60)
        self.wfile.write(stream[len(stream) // 2 if len(REQUESTS) == 7 else 0:])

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




def alive(seconds):
    """Whether a `sleep` of this length still runs."""
    found = subprocess.run(['pgrep', '-f', f'^sleep {seconds}$'], capture_output=True)
    return found.returncode == 0


os.makedirs(WORK, exist_ok=True)
put(f'{WORK}/src/config.rs', 'fn wait() {}\n')
tmux('new-session', '-d', '-x', '100', '-y', '40', '-c', WORK, 'sh', '-c',
     f'OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-tasks --model openai; '
     'echo "exit=$?"; sleep 120')


def shown():
    return '\n'.join(screen())


def requests(count, tries=80):
    for _ in range(tries):
        if len(REQUESTS) >= count:
            return REQUESTS[count - 1]
        time.sleep(0.25)
    fail(f'request {count} never came')


wait_for('auto')
tmux('send-keys', 'BTab')
wait_for('confirm')
tmux('send-keys', 'BTab')
time.sleep(0.5)
tmux('send-keys', '-l', 'start the dev server and go on')
tmux('send-keys', 'Enter')
first = json.loads(requests(1))
run_tool = next(tool for tool in first['tools'] if tool['name'] == 'run')
if 'background' not in run_tool['parameters']['properties']:
    subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
    print('tasks: skipped, tasks are switched off')
    sys.exit(0)
requests(2)
requests(3)
wait_for('task 1')
wait_for('first is up')
print('ok   a server starts, has a row, and the turn goes on and ends')
note = requests(4)
if 'task 1 ended: exit 3' not in note:
    fail('the woken turn does not carry the note')
wait_for('woken: a background task ended')
wait_for('exit 3')
print('ok   it dies, and the note wakes the idle session')
requests(6)
wait_for('second is up')
wait_for('third is up')
wait_for('settled · 2 tasks still running')
if not (alive(STOPPED) and alive(LEFT)):
    fail('the two servers do not run')
# The rows: task 1, ended, then task 2.
time.sleep(1.0)
tmux('send-keys', 'Down')
tmux('send-keys', 'Down')
wait_for('x stop')
tmux('send-keys', 'Enter')
wait_for('main › task 2')
wait_for('task 2 · rows')
if not any(line.strip() == 'second is up' for line in screen()):
    fail('the opened task does not show its output')
print('ok   Enter opens what a task wrote')
tmux('send-keys', 'x')
wait_for('stop task 2?')
wait_for('y stops task 2 · esc keeps it')
tmux('send-keys', 'y')
wait_for('stopped by you')
time.sleep(0.5)
if alive(STOPPED) or not alive(LEFT):
    fail('the stop did not end task 2 and only task 2')
print('ok   one is stopped from its row, and only that one ends')
tmux('send-keys', 'Escape')
time.sleep(3)
if len(REQUESTS) != 6:
    fail("the operator's own stop woke the model")
print('ok   the operator stops a task and nothing wakes')
# Its note goes with the next prompt, to a model that is slow: leaving stops
# that turn too.
tmux('send-keys', '-l', 'what now')
tmux('send-keys', 'Enter')
if 'task 2 ended: stopped by the operator' not in requests(7):
    fail('the next prompt does not carry the note of the stop')
wait_for('esc interrupt')
time.sleep(1.5)
for _ in range(2):
    tmux('send-keys', 'C-c')
    time.sleep(0.2)
# It left in the middle of a turn, which is said by the exit.
wait_for('exit=1')
for _ in range(40):
    if not alive(LEFT):
        break
    time.sleep(0.25)
else:
    fail('a task outlives its session')
print('ok   closing the session leaves nothing running')
print(f'     requests made: {len(REQUESTS)}')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
shutil.rmtree(ROOT, ignore_errors=True)
print('tasks: all ok')
