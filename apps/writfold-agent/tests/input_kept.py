"""Every byte the terminal holds is read, with no further key (#1500).

    python3 input_kept.py path/to/writfold-agent

The program is stopped while the terminal is written to, so the input is all
there before its next read, whatever the load: 1,500 keys and Enter in one
burst, and a paste that ends where the program's read of 1,024 bytes does,
with Enter behind it. Each is sent without another key. Exits 1 on the first
failure.
"""
import fcntl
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
TEXT = open(os.path.join(HERE, '..', 'src', 'provider', 'fixtures', 'text.sse'), 'rb').read()
ROOT = own_home.folder()
os.makedirs(os.path.join(ROOT, 'inventory', 'assets'))
subprocess.run(['git', '-C', ROOT, 'init', '-q'], check=True)
ASKED = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        ASKED.append(json.loads(self.rfile.read(length)))
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(TEXT)))
        self.end_headers()
        self.wfile.write(TEXT)

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
os.environ.update(OPENAI_API_KEY='sk-test-PTY-SENTINEL-0123456789', TERM='xterm-256color',
                  OPENAI_BASE_URL=f'http://127.0.0.1:{server.server_address[1]}')

PID, FD = pty.fork()
if PID == 0:
    fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack('HHHH', 40, 110, 0, 0))
    os.chdir(ROOT)
    os.execv(AGENT, [AGENT, '--kb', ROOT, '--session', 's-input', '--model', 'openai'])


SEEN = bytearray()


def take():
    """One read of what the program writes; false when there is none."""
    if not select.select([FD], [], [], 0.05)[0]:
        return False
    try:
        chunk = os.read(FD, 65536)
    except OSError:
        return False
    SEEN.extend(chunk)
    if b'\x1b[6n' in chunk:
        os.write(FD, b'\x1b[1;1R')
    return True


def until(what, seconds=30):
    """Take what the program writes until `what` holds."""
    end = time.monotonic() + seconds
    while not what() and time.monotonic() < end:
        take()
    return what()


def quiet():
    """The program has written nothing for half a second: it waits for keys."""
    last = [time.monotonic()]

    def still():
        if take():
            last[0] = time.monotonic()
        return time.monotonic() - last[0] > 0.5

    return until(still)


def at_once(written):
    """All of `written` is in the terminal before the program reads any."""
    os.kill(PID, signal.SIGSTOP)
    os.waitpid(PID, os.WUNTRACED)
    assert os.write(FD, written) == len(written)
    os.kill(PID, signal.SIGCONT)


def check(name, written, sent):
    before = len(ASKED)
    at_once(written)
    got = until(lambda: len(ASKED) > before and sent in json.dumps(ASKED[-1]))
    print(('ok   ' if got else 'FAIL ') + name)
    if not got:
        os.kill(PID, signal.SIGKILL)
        sys.exit(1)
    quiet()


# The prompt is up: the terminal is raw and the program reads it.
assert until(lambda: '\u276f'.encode() in SEEN), 'the prompt never showed'
quiet()
check('a burst of 1500 keys and Enter is sent', b'a' * 1500 + b'\r', 'a' * 1500)
# The paste and its two marks are 1,024 bytes: Enter is the next read's.
paste = b'b' * (1024 - len(b'\x1b[200~\x1b[201~'))
check('a paste that fills the read, and Enter, are sent',
      b'\x1b[200~' + paste + b'\x1b[201~\r', paste.decode())
os.kill(PID, signal.SIGKILL)
