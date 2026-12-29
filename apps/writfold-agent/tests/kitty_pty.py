"""shift+enter via the kitty keyboard protocol (#1803).

    python3 kitty_pty.py path/to/writfold-agent

Runs the real `writfold-agent` in a pseudo-terminal against a local fake
provider. When the terminal answers the kitty + DA1 probe with kitty flags,
the session turns on disambiguate mode, shows `shift+enter` in the hint,
treats Shift+Enter (`CSI 13;2 u`) as a newline, sends on plain Enter, and
turns kitty mode off on exit. When only DA1 answers, kitty mode is never
enabled, the hint stays `alt+enter`, and plain Enter sends as before.
"""
import fcntl
import http.server
import json
import os
import pty
import select
import struct
import subprocess
import sys
import tempfile
import termios
import threading
import time

import own_home

AGENT = own_home.binary(1)
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
STREAM = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
KITTY_PROBE = b'\x1b[?u\x1b[c'
KITTY_ON = b'\x1b[>1u'
KITTY_OFF = b'\x1b[<u'
REQUESTS = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append(self.rfile.read(length).decode())
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(STREAM)))
        self.end_headers()
        self.wfile.write(STREAM)

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'


def check(name, ok, shown=b''):
    print(('ok   ' if ok else 'FAIL ') + name)
    if not ok:
        print('    ' + repr(shown[-600:]))
        sys.exit(1)


def read_until(fd, wanted, seconds=10):
    got = b''
    end = time.time() + seconds
    while time.time() < end and wanted not in got:
        ready, _, _ = select.select([fd], [], [], 0.1)
        if ready:
            try:
                chunk = os.read(fd, 8192)
            except OSError:
                break
            if not chunk:
                break
            got += chunk
    return got


def make_repo(root):
    kb = os.path.join(root, 'kb')
    os.makedirs(os.path.join(kb, 'inventory', 'assets'))
    subprocess.run(['git', '-C', kb, 'init', '-q'], check=True)
    with open(os.path.join(kb, 'inventory', 'assets', '.gitkeep'), 'w') as out:
        out.write('')
    subprocess.run(['git', '-C', kb, 'add', '-A'], check=True)
    subprocess.run(
        ['git', '-C', kb, '-c', 'user.name=t', '-c', 'user.email=t@example.invalid',
         'commit', '-q', '-m', 'init'],
        check=True,
    )
    return kb


def spawn_agent(root, kb, session_id):
    home = os.path.join(root, 'home')
    os.makedirs(home, exist_ok=True)
    pid, fd = pty.fork()
    if pid == 0:
        os.chdir(kb)
        os.environ['HOME'] = home
        os.environ['XDG_STATE_HOME'] = os.path.join(root, 'state')
        os.environ['OPENAI_API_KEY'] = 'sk-test-kitty'
        os.environ['OPENAI_BASE_URL'] = BASE
        os.environ['WRITFOLD_SCREEN'] = 'inline'
        os.execv(AGENT, [AGENT, '--kb', kb, '--session', session_id, '--model', 'openai'])
    winsize = struct.pack('HHHH', 30, 110, 0, 0)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, winsize)
    return pid, fd


def run_case(root, kb, kitty_supported):
    REQUESTS.clear()
    label = 'kitty supported' if kitty_supported else 'kitty absent'
    pid, fd = spawn_agent(root, kb, 's-kitty-yes' if kitty_supported else 's-kitty-no')
    try:
        out = read_until(fd, KITTY_PROBE, 8)
        check(f'{label}: sent kitty + DA1 probe', KITTY_PROBE in out, out)
        os.write(fd, b'\x1b[?0u\x1b[?62;c' if kitty_supported else b'\x1b[?62;c')
        out += read_until(fd, b'pager', 10)
        check(f'{label}: initial prompt drawn', b'pager' in out, out)
        if kitty_supported:
            check(f'{label}: enabled kitty mode', KITTY_ON in out, out)
        else:
            check(f'{label}: did not enable kitty mode', KITTY_ON not in out, out)
        os.write(fd, b'/help\r')
        hint = b'shift+enter' if kitty_supported else b'alt+enter'
        help_out = read_until(fd, hint, 10)
        check(f'{label}: /help shows {hint.decode()}', hint in help_out, help_out)
        if not kitty_supported:
            check(f'{label}: /help does not name shift+enter', b'shift+enter' not in help_out, help_out)
        # Close the /help pager before typing at the prompt.
        os.write(fd, b'q')
        closed = read_until(fd, b'ESC', 5)
        check(f'{label}: closed /help pager', b'ESC' in closed, closed)
        if kitty_supported:
            os.write(fd, b'up')
            time.sleep(0.1)
            # Kitty Shift+Enter: CSI 13;2 u
            os.write(fd, b'\x1b[13;2u')
            time.sleep(0.2)
            check(f'{label}: shift+enter did not send', len(REQUESTS) == 0, closed)
            os.write(fd, b'down\r')
            deadline = time.time() + 10
            while not REQUESTS and time.time() < deadline:
                read_until(fd, b'never', 0.1)
            check(f'{label}: Enter sent prompt', len(REQUESTS) == 1, closed)
            payload = json.loads(REQUESTS[0])
            text = json.dumps(payload)
            check(f'{label}: prompt holds both lines', 'up\\ndown' in text, text.encode())
        else:
            os.write(fd, b'plain\r')
            deadline = time.time() + 10
            while not REQUESTS and time.time() < deadline:
                read_until(fd, b'never', 0.1)
            check(f'{label}: Enter sent prompt', len(REQUESTS) == 1, closed)
            check(f'{label}: prompt holds text', 'plain' in REQUESTS[0], REQUESTS[0].encode())
        # Wait for the turn to settle, then exit cleanly via Ctrl+D.
        out += read_until(fd, b'\x1b[?25h', 0.4)
        os.write(fd, b'\x04')
        tail = read_until(fd, b'\x1b[?25h', 8)
        if kitty_supported:
            check(f'{label}: restored KITTY_OFF on exit', KITTY_OFF in tail, tail)
        else:
            check(f'{label}: no KITTY_OFF on exit', KITTY_OFF not in tail, tail)
    finally:
        try:
            os.close(fd)
        except OSError:
            pass
        try:
            os.kill(pid, 9)
        except ProcessLookupError:
            pass
        os.waitpid(pid, 0)


with tempfile.TemporaryDirectory() as root:
    kb = make_repo(root)
    run_case(root, kb, True)
    run_case(root, kb, False)
print('kitty_pty: ok')
