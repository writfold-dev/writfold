"""Capture a real PTY session with WRITFOLD_RECORD=<file> (#1797):

    python3 record_pty.py path/to/writfold-agent path/to/writfold record.jsonl pty.raw

Starts a real writfold-agent session in a pseudo-terminal with a fixed size
and deterministic theme env, sends a few keys and a prompt to a local scripted
provider, receives the streamed answer, and saves both the WRITFOLD_RECORD
JSONL and the raw PTY output bytes so the Rust unit test can replay the JSONL
and assert byte-for-byte frame equality.
"""
import fcntl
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
import threading
import time

import own_home

AGENT = own_home.binary(1)
WRITFOLD = own_home.binary(2)
RECORD_PATH = os.path.abspath(sys.argv[3])
PTY_OUT = os.path.abspath(sys.argv[4])
ROOT = own_home.folder('writfold-record-')
KB = os.path.join(ROOT, 'kb')
ANSI = re.compile(rb'\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*\x07')


def sse(event, body):
    return f'event: {event}\ndata: {json.dumps(body)}\n\n'.encode()


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        self.rfile.read(length)
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.end_headers()
        self.wfile.write(sse('response.output_text.delta', {
            'type': 'response.output_text.delta',
            'delta': 'Deterministic replay reply.',
        }))
        self.wfile.flush()
        time.sleep(0.05)
        self.wfile.write(sse('response.completed', {
            'type': 'response.completed',
            'response': {'id': 'r1', 'status': 'completed',
                         'usage': {'input_tokens': 12, 'output_tokens': 6}},
        }))
        self.wfile.flush()

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'


def run(*cmd, cwd=KB):
    return subprocess.check_output(cmd, cwd=cwd, text=True, stderr=subprocess.STDOUT)


os.makedirs(KB)
run('git', 'init', '-q')
run(WRITFOLD, 'kb', 'init')
with open(f'{KB}/README.md', 'w') as f:
    f.write('hello\n')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
RUN = next(w for w in run(WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo',
                          '--task', 'review', '--note', 'start').split() if w.startswith('run-'))

pid, fd = pty.fork()
if pid == 0:
    os.chdir(KB)
    os.environ.update(
        WRITFOLD_SCREEN='inline',
        WRITFOLD_RECORD=RECORD_PATH,
        OPENAI_API_KEY='k',
        OPENAI_BASE_URL=BASE,
        TERM='xterm-256color',
        COLORTERM='truecolor',
    )
    os.environ.pop('NO_COLOR', None)
    os.environ.pop('WRITFOLD_ASCII', None)
    os.environ.pop('COLORFGBG', None)
    time.sleep(0.1)
    os.execv(AGENT, [AGENT, '--kb', KB, '--run', RUN, '--session', 's-rec', '--model', 'openai'])

fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack('HHHH', 30, 100, 0, 0))
buf = bytearray()


def read_once(timeout):
    if not select.select([fd], [], [], max(0.0, timeout))[0]:
        return False
    try:
        got = os.read(fd, 65536)
    except OSError:
        return False
    if not got:
        return False
    buf.extend(got)
    for _ in range(got.count(b'\x1b[6n')):
        os.write(fd, b'\x1b[1;1R')
    return True


def text(since=0):
    return ANSI.sub(b'', bytes(buf[since:])).decode(errors='replace')


def until(pred, what, seconds=20.0):
    end = time.monotonic() + seconds
    while not pred():
        if time.monotonic() > end:
            os.kill(pid, signal.SIGKILL)
            os.waitpid(pid, 0)
            sys.exit(f'FAIL: timeout waiting for {what}\n{text()[-1500:]}')
        read_once(0.05)


def drain(quiet_s=0.3):
    while read_once(quiet_s):
        pass


until(lambda: 'ESC×2 rewind' in text(), 'prompt ready')
drain(0.3)

for ch in b'hi':
    os.write(fd, bytes([ch]))
    drain(0.08)

mark = len(buf)
os.write(fd, b'\r')
until(lambda: 'Deterministic replay reply.' in text(mark), 'reply shown')
until(lambda: 'ESC×2 rewind' in text(mark), 'returned to idle')
drain(0.3)

# Quit cleanly (Ctrl+C twice on empty prompt) so Recorder flushes cleanly.
os.write(fd, b'\x03')
drain(0.15)
os.write(fd, b'\x03')
end = time.monotonic() + 5.0
while time.monotonic() < end:
    try:
        done, _ = os.waitpid(pid, os.WNOHANG)
        if done != 0:
            break
    except ChildProcessError:
        break
    read_once(0.05)
else:
    os.kill(pid, signal.SIGKILL)
    os.waitpid(pid, 0)
os.close(fd)

with open(PTY_OUT, 'wb') as out:
    out.write(buf)
print(f'record_pty: captured {len(buf)} raw bytes and {RECORD_PATH}')
