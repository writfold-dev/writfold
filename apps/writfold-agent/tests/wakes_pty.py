"""Nothing the interface shows waits for its longest sleep (#1793).

    python3 wakes_pty.py path/to/writfold-agent path/to/writfold

One session, with every screen and list whose content a thread finds: the
models, the earlier sessions, the changes, the KB's looks, the use, the
report drafts, a copied answer, and an event of the plan that another process
writes. After each the terminal is left alone for longer than the longest
sleep. A frame that only the end of that sleep brought is written to a log,
and `own_home` fails this script, and every other one, for it; `/status` says
their number.

Then a question that nobody answers, with `[ask] wait_s`: it ends when it
says, in a first sitting and in the one after a resume (#1828). Exits 1 on a
failure.
"""
import http.server
import json
import os
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import termios
import fcntl
import threading
import time

import own_home

AGENT, WRITFOLD = own_home.binary(1), own_home.binary(2)
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
CALL = open(os.path.join(FIXTURES, 'call.sse')).read()
WAIT_S = 4
ANSWERS = []
POSTS = []
ROOT = own_home.folder()
KB = f'{ROOT}/kb'
LONGEST = 2.4
ANSI = re.compile(rb'\x1b(\[[0-9;?]*[a-zA-Z]|\][^\x07]*\x07)')


def edit():
    """The recorded call, asking for an edit: in confirm mode it asks."""
    args = json.dumps({'path': 'a.txt', 'before': 'two', 'after': 'three'})
    rows = []
    for event in CALL.split('\n\n'):
        head, _, data = event.partition('data: ')
        if not data or 'function_call_arguments.delta' in event:
            continue
        data = json.loads(data)
        if 'arguments' in data:
            data['arguments'] = args
        if data.get('item', {}).get('type') == 'function_call':
            data['item']['name'] = 'edit'
            if data['item']['arguments']:
                data['item']['arguments'] = args
        rows.append(f'{head}data: {json.dumps(data)}\n\n')
    return ''.join(rows).encode()


class Handler(http.server.BaseHTTPRequestHandler):
    def answer(self, kind, body):
        self.send_response(200)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        # The list comes late, so that a frame shows it being fetched first.
        time.sleep(0.5)
        self.answer('application/json', json.dumps({'object': 'list', 'data': [
            {'id': 'gpt-6.3-astra', 'object': 'model', 'created': 1, 'owned_by': 't'}]}).encode())

    def do_POST(self):
        POSTS.append(time.monotonic())
        self.rfile.read(int(self.headers.get('Content-Length', '0')))
        self.answer('text/event-stream', edit() if ANSWERS and ANSWERS.pop(0) else TEXT)

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()


def run(*cmd):
    return subprocess.check_output(cmd, cwd=KB, text=True, stderr=subprocess.STDOUT)


os.makedirs(f'{KB}/inventory/assets')
open(f'{KB}/inventory/assets/.gitkeep', 'w').close()
with open(f'{KB}/a.txt', 'w') as made:
    made.write('one\n')
run('git', 'init', '-q')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
RUN = next(word for word in run(WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo',
                                '--task', 'review', '--note', 'start').split() if word.startswith('run-'))
with open(f'{KB}/a.txt', 'w') as made:
    made.write('two\n')

WROTE = bytearray()


def begin(*args):
    """The program on a new terminal: its process, and the terminal."""
    pid, fd = pty.fork()
    if pid == 0:
        os.chdir(KB)
        # No program of the operator's may be given the copied text.
        os.environ.update(OPENAI_API_KEY='k', TERM='xterm-256color', PATH='/usr/bin:/bin',
                          OPENAI_BASE_URL=f'http://127.0.0.1:{server.server_address[1]}')
        for name in ('DISPLAY', 'WAYLAND_DISPLAY', 'WSL_DISTRO_NAME', 'WSL_INTEROP', 'TMUX'):
            os.environ.pop(name, None)
        time.sleep(0.2)
        os.execv(AGENT, [AGENT, '--kb', KB, '--run', RUN, '--model', 'openai', *args])
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack('HHHH', 45, 120, 0, 0))
    return pid, fd


def end():
    os.kill(pid, signal.SIGKILL)
    os.waitpid(pid, 0)
    os.close(fd)


def left_alone(seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if select.select([fd], [], [], max(0, end - time.monotonic()))[0]:
            try:
                got = os.read(fd, 65536)
            except OSError:
                sys.exit(f'FAIL: the program ended\n{shown(0)[-1500:]}')
            WROTE.extend(got)
            for _ in range(got.count(b'\x1b[6n')):
                os.write(fd, b'\x1b[1;1R')


def shown(at):
    return ANSI.sub(b'', bytes(WROTE[at:])).decode(errors='replace')


def late():
    try:
        with open(own_home.LATE_LOG) as log:
            return log.read().count('\n')
    except FileNotFoundError:
        return 0


failed = False


def step(what, keys, word=None, close=True):
    """Send `keys`, leave the terminal alone, and look for `word`."""
    global failed
    at, before = len(WROTE), late()
    if isinstance(keys, str):
        # What an earlier list left in the prompt goes first.
        os.write(fd, b'\x15')
        left_alone(0.2)
        os.write(fd, keys.encode())
        left_alone(0.4)
        os.write(fd, b'\r')
    elif keys:
        keys()
    left_alone(LONGEST)
    came = word is None or word in shown(at)
    ok = came and late() == before
    failed |= not ok
    print(f'{"ok  " if ok else "FAIL"} {what}' + ('' if ok else f'\n{shown(at)[-2500:]}'), flush=True)
    if close:
        os.write(fd, b'\x1b')
        left_alone(0.6)


def planned():
    folder = f'{KB}/runs/{RUN}/plan'
    os.makedirs(folder, exist_ok=True)
    with open(f'{folder}/another.json', 'w') as made:
        made.write('{}\n')


pid, fd = begin('--session', 's-wakes', '--mode', 'auto')
step('the start', None, 'for commands', close=False)
at = len(WROTE)
step('an answer', 'say it', 'Café is open', close=False)
# The session took the prompt at once: nothing is to say that it waits.
if 'waiting for the session' in shown(at):
    failed = True
    print('FAIL a prompt sent after a rest is said to wait')
step('the models', '/model ', close=True)
step('the earlier sessions', '/resume', close=True)
step('the changes', '/diff', 'a.txt', close=True)
step('the use', '/usage', close=True)
step('the report drafts', '/reports', close=True)
step('a copied answer', '/copy', close=False)
left_alone(3)
step('the KB', '/kb', close=True)
step("another process's event of the plan", planned, close=False)
step('nothing at all', None, close=False)
before = len(WROTE)
step('/status', '/status', 'signed in', close=False)
if 'slow look' in shown(before):
    failed = True
    print('FAIL /status counts a frame that waited')
end()


def asked(what):
    """Have it ask, answer nothing, and time the question."""
    global failed
    at = len(WROTE)
    ANSWERS[:], before = [True, False], len(POSTS)
    os.write(fd, b'change it')
    left_alone(0.4)
    os.write(fd, b'\r')
    begun = time.monotonic()
    while 'run this call, once' not in shown(at) and time.monotonic() < begun + 20:
        left_alone(0.05)
    begun = time.monotonic()
    # The model is asked again when the question ended.
    while len(POSTS) < before + 2 and time.monotonic() < begun + WAIT_S + 15:
        left_alone(0.05)
    stood = time.monotonic() - begun
    left_alone(1)
    ok = WAIT_S - 0.5 < stood < WAIT_S + 2
    failed |= not ok
    print(f'{"ok  " if ok else "FAIL"} {what}: a question of {WAIT_S} s stood for {stood:.1f}'
          + ('' if ok else f'\n{shown(at)[-2500:]}'), flush=True)


config = os.path.join(os.environ['HOME'], '.config', 'writfold')
os.makedirs(config, exist_ok=True)
with open(f'{config}/harness.toml', 'w') as made:
    made.write(f'schema = "writfold-harness/1"\n\n[ask]\nwait_s = {WAIT_S}\n')
pid, fd = begin('--session', 's-asks', '--mode', 'confirm')
left_alone(2)
asked('the first sitting')
left_alone(1)
end()
pid, fd = begin('--resume', 's-asks', '--mode', 'confirm')
left_alone(2)
asked('after a resume')
end()
sys.exit(1 if failed else 0)
