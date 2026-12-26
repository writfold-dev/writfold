"""The first-start question and a paste, through tmux (#1608).

    python3 paste_pty.py path/to/writfold-agent path/to/writfold

The operator's home holds programs the question would show. Text is pasted
while it stands, then Enter is pressed: nothing is answered, nothing is
written, and the text stays in the prompt. An arrow and Enter then answer.
Nothing is written outside the script's own folder. Exits 1 on failure.
"""
import http.server
import json
import os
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
HOME = os.path.join(ROOT, 'home')
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
REQUESTS = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append((self.headers.get('Authorization'), self.rfile.read(length).decode()))
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(TEXT)))
        self.end_headers()
        self.wfile.write(TEXT)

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
put(f'{KB}/Cargo.toml', '[package]\nname = "x"\n')
put(f'{HOME}/.cargo/bin/cargo', '#!/bin/sh\n')
os.chmod(f'{HOME}/.cargo/bin/cargo', 0o755)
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


put(f'{HOME}/.local/bin/gh', '#!/bin/sh\necho stand-in-gh-ran\n')
os.chmod(f'{HOME}/.local/bin/gh', 0o755)


def session(name):
    tmux('new-session', '-d', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
         f'HOME={HOME} PATH="{HOME}/.cargo/bin:{HOME}/.local/bin:$PATH" OPENAI_API_KEY={KEY} '
         f'OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
         f'"{AGENT}" --kb "{KB}" --run {RUN} --session {name} --model openai; '
         'echo "exit=$?"; sleep 120')
    wait_for('auto')


def given(count):
    """The last tool result of request `count`."""
    for _ in range(80):
        if len(REQUESTS) >= count:
            items = json.loads(REQUESTS[count - 1][1])['input']
            return [str(item['output']) for item in items if item.get('type') == 'function_call_output'][-1]
        time.sleep(0.25)
    fail(f'request {count} never came')


def refused():
    path = f'{HOME}/.config/writfold/refused-tool-roots'
    return open(path).read() if os.path.exists(path) else ''


def rows():
    return '\n'.join(line for line in screen() if line.strip())


def written():
    found = []
    for name in ('refused-tool-roots', 'added-tool-roots'):
        if os.path.exists(f'{HOME}/.config/writfold/{name}'):
            found.append(name)
    return found


def check(said, holds):
    print(('ok   ' if holds else 'FAIL ') + said)
    if not holds:
        print(rows())
        own_home.kill_server(SOCK)
        sys.exit(1)


session('s-paste')
# A first key or a new size wakes a quiet prompt, and the question opens.
time.sleep(3)
tmux('resize-window', '-x', '111')
wait_for('show nothing')
tmux('set-buffer', '-b', 'p', 'a pasted prompt, two lines\nof it')
tmux('paste-buffer', '-p', '-b', 'p')
time.sleep(1.5)
check('the paste is in the prompt', 'a pasted prompt, two lines' in rows())
tmux('send-keys', 'y')
tmux('send-keys', 'Enter')
time.sleep(2)
check('enter after a paste answers nothing', not written())
check('it sends the prompt', len(REQUESTS) == 1 and 'of ity' in REQUESTS[0][1])
check('the question still stands', 'show nothing' in rows())
check('it says how to answer', own_home.WAITS in rows())
tmux('send-keys', 'C-g')
time.sleep(0.5)
tmux('send-keys', 'Up')
time.sleep(0.5)
tmux('send-keys', 'Down')
time.sleep(0.5)
tmux('send-keys', 'Enter')
time.sleep(2)
check('ctrl+g, an arrow and enter answer', written() == ['refused-tool-roots'])
own_home.kill_server(SOCK)
