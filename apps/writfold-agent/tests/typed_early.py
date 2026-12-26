"""What is typed before the program reads is what was typed (#1500).

    python3 typed_early.py path/to/writfold-agent

The terminal is written to before the program is started, so the bytes are
there while it is still in line mode, whatever the load. An `enter` after one
line sends it; line ends inside what was typed stay line ends, as a paste made
then has them. Exits 1 on the first failure.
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


def check(name, early, later, sent, screen):
    """Start a session with `early` already typed, type `later` once the
    prompt is up, and see that `sent` is the prompt the model gets."""
    kb = own_home.folder()
    os.makedirs(os.path.join(kb, 'inventory', 'assets'))
    subprocess.run(['git', '-C', kb, 'init', '-q'], check=True)
    pid, fd = pty.fork()
    if pid == 0:
        fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack('HHHH', 40, 110, 0, 0))
        os.chdir(kb)
        os.environ['WRITFOLD_SCREEN'] = screen
        # The keys are written while this waits: none is read in raw mode.
        time.sleep(1)
        os.execv(AGENT, [AGENT, '--kb', kb, '--session', 's-early', '--model', 'openai'])
    os.write(fd, early)
    seen = bytearray()

    def until(what, seconds=60):
        end = time.monotonic() + seconds
        while not what() and time.monotonic() < end:
            if not select.select([fd], [], [], 0.05)[0]:
                continue
            try:
                chunk = os.read(fd, 65536)
            except OSError:
                break
            seen.extend(chunk)
            if b'\x1b[6n' in chunk:
                os.write(fd, b'\x1b[1;1R')
        return what()

    before = len(ASKED)
    if later:
        # The prompt is up and holds what was typed early. Before the paste
        # marks are asked for, the terminal's own echo shows the words too.
        raw = b'\x1b[?2004h'
        until(lambda: raw in seen and b'second' in seen.split(raw, 1)[1])
        os.write(fd, later)
    got = until(lambda: len(ASKED) > before)
    users = [item for item in ASKED[-1]['input'] if item.get('role') == 'user'] if got else []
    said = json.dumps(users[-1]) if users else ''
    ok = got and json.dumps(sent)[1:-1] in said
    print(('ok   ' if ok else 'FAIL ') + f'{name} ({screen})')
    os.kill(pid, signal.SIGKILL)
    os.waitpid(pid, 0)
    if not ok:
        print('    ' + (said or repr(bytes(seen[-600:]))))
        sys.exit(1)


for screen in ['inline', 'full']:
    check('a line and its enter typed early are sent', b'drip please\r', b'', 'drip please', screen)
    check('line ends inside what was typed early stay', b'first\rsecond\r', b'\r',
          'first\nsecond', screen)
