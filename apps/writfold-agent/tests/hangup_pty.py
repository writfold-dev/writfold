"""A session whose terminal goes away leaves (#1178).

    python3 hangup_pty.py path/to/writfold-agent [--no-commands]

The pseudo-terminal's other side is closed, with `SIGHUP` as usual and
ignored (as under `nohup`), at an idle prompt, while a command runs and while
a reply streams; and `SIGHUP` alone. Each time the process ends within
seconds, its command is stopped and the journal ends with `session-end`.
Exits 1 on the first failure. `--no-commands` leaves out the scenes that need
a command to run, for a host with no sandbox.
"""
import fcntl
import glob
import http.server
import json
import os
import pty
import select
import signal
import struct
import subprocess
import sys
import termios
import threading
import time

import own_home

AGENT = own_home.binary(1)
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
ROOT = own_home.folder()
CALL = open(os.path.join(FIXTURES, 'call.sse')).read()
TEXT = open(os.path.join(FIXTURES, 'text.sse')).read()
SCENE = {}


def runs(command):
    """The recorded call, asking to run `command`."""
    rows = []
    for event in CALL.split('\n\n'):
        head, _, data = event.partition('data: ')
        if not data or 'function_call_arguments.delta' in event:
            continue
        data = json.loads(data)
        args = json.dumps({'command': command})
        if 'arguments' in data:
            data['arguments'] = args
        if data.get('item', {}).get('type') == 'function_call':
            data['item']['name'] = 'run'
            if data['item']['arguments']:
                data['item']['arguments'] = args
        rows.append(f'{head}data: {json.dumps(data)}\n\n')
    return ''.join(rows)


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get('Content-Length', '0'))).decode()
        SCENE['asked'] = True
        stream = TEXT
        if SCENE['kind'] == 'command' and 'function_call_output' not in body:
            stream = runs(f'sleep {SCENE["sleep"]}; echo done')
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Connection', 'close')
        self.end_headers()
        try:
            for block in stream.split('\n\n'):
                self.wfile.write((block + '\n\n').encode())
                self.wfile.flush()
                if SCENE['kind'] == 'stream' and 'output_text.delta' in block:
                    time.sleep(30)
        except OSError:
            pass
        self.close_connection = True

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.daemon_threads = True
threading.Thread(target=server.serve_forever, daemon=True).start()
os.environ.update(OPENAI_API_KEY='sk-test-PTY-SENTINEL-0123456789', TERM='xterm-256color',
                  OPENAI_BASE_URL=f'http://127.0.0.1:{server.server_address[1]}')


def check(name, ok, shown=''):
    print(('ok   ' if ok else 'FAIL ') + name)
    if not ok:
        print('    ' + repr(shown)[-1500:])
        sys.exit(1)


def cpu(pid):
    with open(f'/proc/{pid}/stat') as stat:
        fields = stat.read().rsplit(')', 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf('SC_CLK_TCK')


def sleepers():
    found = subprocess.run(['pgrep', '-f', f'sleep {SCENE["sleep"]}'], capture_output=True, text=True)
    return [int(pid) for pid in found.stdout.split()]


class Session:
    def __init__(self, kb, ignored):
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack('HHHH', 40, 110, 0, 0))
            if ignored:
                signal.signal(signal.SIGHUP, signal.SIG_IGN)
            os.chdir(kb)
            os.execv(AGENT, [AGENT, '--kb', kb, '--session', 's-gone', '--model', 'openai'])
        self.seen = b''

    def until(self, what, seconds=30):
        end = time.time() + seconds
        while time.time() < end and not what():
            if select.select([self.fd], [], [], 0.05)[0]:
                try:
                    chunk = os.read(self.fd, 65536)
                except OSError:
                    # The process gave the terminal up.
                    time.sleep(0.02)
                    continue
                self.seen += chunk
                if b'\x1b[6n' in chunk:
                    os.write(self.fd, b'\x1b[1;1R')
        return what()

    def ended(self):
        return os.waitid(os.P_PID, self.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT) is not None


def gone(name, kind, ignored=False, hangup=None):
    if kind == 'command' and '--no-commands' in sys.argv:
        print(f'skip {name}: no command runs without a sandbox')
        return
    kb = own_home.folder()
    os.makedirs(os.path.join(kb, 'inventory', 'assets'))
    subprocess.run(['git', '-C', kb, 'init', '-q'], check=True)
    SCENE.clear()
    SCENE.update(kind=kind, asked=False, sleep=f'311.{os.getpid()}{len(name)}')
    session = Session(kb, ignored)
    check(f'{name}: the session opens', session.until(lambda: b'auto' in session.seen), session.seen)
    pattern = os.path.join(kb, '.git', 'writfold', 'journal', '*s-gone.jsonl')

    def up():
        # Leaving does not wait for a start that is still under way.
        return any('"site":"session-start"' in open(path).read() for path in glob.glob(pattern))

    check(f'{name}: the session has started', session.until(up), session.seen)
    session.until(lambda: False, 1)
    if kind != 'idle':
        os.write(session.fd, b'go')
        session.until(lambda: False, 0.3)
        os.write(session.fd, b'\r')
        busy = sleepers if kind == 'command' else lambda: SCENE['asked']
        check(f'{name}: the turn is under way', session.until(busy), session.seen)
        session.until(lambda: False, 1)
    used = cpu(session.pid)
    if hangup:
        os.kill(session.pid, hangup)
        session.until(session.ended, 8)
    else:
        os.close(session.fd)
    end = time.time() + 8
    spent = 0.0
    while time.time() < end and not session.ended():
        spent = cpu(session.pid) - used
        time.sleep(0.05)
    ended = session.ended()
    if not ended:
        os.kill(session.pid, signal.SIGKILL)
    os.waitpid(session.pid, 0)
    check(f'{name}: the process ends', ended, f'{spent:.1f} s of CPU')
    time.sleep(0.5)
    left = sleepers()
    for pid in left:
        os.kill(pid, signal.SIGKILL)
    check(f'{name}: no command is left', not left, left)
    [journal] = glob.glob(pattern)
    with open(journal, 'rb') as lines:
        data = lines.read()
    rows = [json.loads(row) for row in data.splitlines()]
    last = json.dumps(rows[-1])
    check(f'{name}: the journal is whole and ends the session',
          data.endswith(b'\n') and 'session-end' in last, last)
    if hangup:
        check(f'{name}: the terminal is given back', b'\x1b[?2004l' in session.seen, session.seen[-300:])
        os.close(session.fd)


gone('idle, closed', 'idle')
gone('idle, closed, no SIGHUP', 'idle', ignored=True)
gone('command, closed', 'command')
gone('command, closed, no SIGHUP', 'command', ignored=True)
gone('stream, closed, no SIGHUP', 'stream', ignored=True)
gone('command, SIGHUP alone', 'command', hangup=signal.SIGHUP)
print('hangup: ok')
