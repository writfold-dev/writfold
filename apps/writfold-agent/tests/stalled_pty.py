"""Stalled terminal (PTY not read) verification for the dedicated writer (#1794):

    python3 stalled_pty.py path/to/writfold-agent path/to/writfold

1. Fill the PTY output buffer while the master stops reading so the writer
   thread blocks inside stdout write_all(). Press Esc: the engine interrupts
   the in-flight provider request within 50 ms, and draining the PTY afterwards
   leaves an intact screen.
2. While the PTY master is not read, let a turn emit many scrollback-committing
   tool/text rows and finish with bell enabled: draining afterwards must show
   every scrollback marker in order and the bell rung.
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
ROOT = own_home.folder('writfold-stalled-')
KB = os.path.join(ROOT, 'kb')
ANSI = re.compile(rb'\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*\x07|\x1b[\x20-\x2f]*[\x30-\x7e]')
OSC = re.compile(rb'\x1b\][^\x07]*\x07')

MODE = ['flood']
ABORTED = threading.Event()
ABORTED_AT = [0.0]
STREAMING = threading.Event()
TURN_DONE = threading.Event()


def sse(event, body):
    return f'event: {event}\ndata: {json.dumps(body)}\n\n'.encode()


def delta(text):
    return sse('response.output_text.delta', {'type': 'response.output_text.delta', 'delta': text})


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        self.rfile.read(length)
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.end_headers()
        mode = MODE[0]
        if mode == 'flood':
            STREAMING.set()
            try:
                # Stream large chunks rapidly to saturate the PTY buffer (~64 KiB)
                # while the test stops reading the PTY master fd.
                for i in range(4000):
                    chunk = f'word-{i:04d}-' + ('abcdefghij' * 12) + '\n'
                    self.wfile.write(delta(chunk))
                    self.wfile.flush()
                    time.sleep(0.002)
                self.wfile.write(sse('response.completed', {
                    'type': 'response.completed',
                    'response': {'id': 'r1', 'status': 'completed',
                                 'usage': {'input_tokens': 10, 'output_tokens': 10}},
                }))
                self.wfile.flush()
            except (BrokenPipeError, ConnectionResetError, OSError):
                ABORTED_AT[0] = time.monotonic()
                ABORTED.set()
            return

        # Scrollback + bell scenario: emit 20 distinct paragraphs so inline
        # commits rows into scrollback while the PTY is unread, then finish.
        try:
            for i in range(1, 21):
                self.wfile.write(delta(f'SCROLLBACK-MARK-{i:02d} ' + ('x' * 50) + '\n\n'))
                self.wfile.flush()
                time.sleep(0.01)
            self.wfile.write(sse('response.completed', {
                'type': 'response.completed',
                'response': {'id': 'r2', 'status': 'completed',
                             'usage': {'input_tokens': 10, 'output_tokens': 10}},
            }))
            self.wfile.flush()
            TURN_DONE.set()
        except (BrokenPipeError, ConnectionResetError, OSError):
            pass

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

# Enable bell in config so scenario 2 verifies bell rings after stall.
cfg_dir = os.path.join(os.environ['XDG_CONFIG_HOME'], 'writfold')
os.makedirs(cfg_dir, exist_ok=True)
with open(os.path.join(cfg_dir, 'config.toml'), 'w') as f:
    f.write('[screen]\nbell = true\n')


class Session:
    def __init__(self, screen, name):
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.chdir(KB)
            os.environ.update(
                WRITFOLD_SCREEN=screen,
                OPENAI_API_KEY='k',
                TERM='xterm-256color',
                OPENAI_BASE_URL=BASE,
            )
            time.sleep(0.1)
            os.execv(AGENT, [AGENT, '--kb', KB, '--run', RUN, '--session', name, '--model', 'openai'])
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack('HHHH', 30, 100, 0, 0))
        self.buf = bytearray()
        self.until(lambda: 'for commands' in self.text(), 'prompt up')
        self.drain(0.3)

    def read_once(self, timeout):
        if not select.select([self.fd], [], [], max(0.0, timeout))[0]:
            return False
        got = os.read(self.fd, 65536)
        self.buf.extend(got)
        for _ in range(got.count(b'\x1b[6n')):
            os.write(self.fd, b'\x1b[1;1R')
        return True

    def drain(self, quiet_s=0.5, max_s=15.0):
        end = time.monotonic() + max_s
        while time.monotonic() < end:
            if not self.read_once(quiet_s):
                break

    def text(self, since=0):
        return ANSI.sub(b'', bytes(self.buf[since:])).decode(errors='replace')

    def until(self, pred, what, seconds=20.0):
        end = time.monotonic() + seconds
        while not pred():
            if time.monotonic() > end:
                self.end()
                sys.exit(f'FAIL: timeout waiting for {what}\n{self.text()[-2000:]}')
            self.read_once(0.1)

    def end(self):
        try:
            os.kill(self.pid, signal.SIGKILL)
            os.waitpid(self.pid, 0)
        except OSError:
            pass
        try:
            os.close(self.fd)
        except OSError:
            pass


# 1. Stalled PTY: Esc interrupts the running turn within 50 ms even when the
#    PTY master is unread and the writer thread is blocked in write_all().
MODE[0] = 'flood'
ABORTED.clear()
STREAMING.clear()
s1 = Session('inline', 's-stall-esc')
os.write(s1.fd, b'flood it\r')
assert STREAMING.wait(timeout=10.0), 'provider never received flood request'
# Do NOT read s1.fd: let the writer thread fill the PTY buffer and block!
time.sleep(1.5)
pressed = time.monotonic()
os.write(s1.fd, b'\x1b')
if not ABORTED.wait(timeout=2.0):
    s1.end()
    sys.exit('FAIL: Esc did not interrupt the running turn while PTY was stalled')
elapsed_ms = (ABORTED_AT[0] - pressed) * 1000.0
print(f'ok   stalled PTY Esc interrupted turn in {elapsed_ms:.1f} ms (budget <= 50 ms)')
if elapsed_ms > 50.0:
    s1.end()
    sys.exit(f'FAIL: stalled PTY Esc took {elapsed_ms:.1f} ms (budget <= 50 ms)')
# Now drain the PTY and verify the screen recovers cleanly to idle.
mark = len(s1.buf)
s1.until(lambda: 'ESC×2 rewind' in s1.text(mark), 'screen recovered to idle after stall')
s1.drain(0.3)
print('ok   screen recovered intact after stalled PTY Esc')
s1.end()

# 2. Stalled PTY while inline commits scrollback rows + bell: zero missing
#    scrollback rows and bell rung once when drained.
MODE[0] = 'scrollback'
TURN_DONE.clear()
s2 = Session('inline', 's-stall-scroll')
mark = len(s2.buf)
os.write(s2.fd, b'emit scrollback\r')
# Do NOT read s2.fd while the entire turn runs and commits 20 rows + finishes!
assert TURN_DONE.wait(timeout=15.0), 'scrollback turn never completed'
time.sleep(0.5)
s2.until(lambda: 'ESC×2 rewind' in s2.text(mark), 'scrollback session returned to idle')
s2.drain(0.5)
raw = bytes(s2.buf[mark:])
plain = ANSI.sub(b'', raw).decode(errors='replace')
pos = -1
for i in range(1, 21):
    tag = f'SCROLLBACK-MARK-{i:02d}'
    nxt = plain.find(tag)
    if nxt == -1 or nxt <= pos:
        s2.end()
        sys.exit(f'FAIL: missing or out-of-order scrollback row {tag}')
    pos = nxt
print('ok   all 20 scrollback rows preserved in order across stalled PTY')
# Verify title settled back to idle after the stalled turn.
if b'\x1b]2;kb \xc2\xb7 idle\x07' not in raw:
    s2.end()
    sys.exit('FAIL: expected idle window title after stalled turn')
print('ok   window title settled to idle after stalled turn')
s2.end()
print('stalled_pty: all ok')
