"""A program under home that commands cannot see (#956), through tmux.

    python3 roots_pty.py path/to/writfold-agent path/to/writfold

A stand-in `gh` sits in a `.local/bin` of a made-up home. The model runs
it, the refusal says the operator is being asked, and the box names the
exact folder. After yes the same command finds it, the folder is in the
operator's own state and not in the repository, and a new session finds it
without asking. Needs containment (bubblewrap). Exits 1 on the first failure.
"""
import http.server
import json
import os
import subprocess
import sys
import tempfile
import threading
import time

# These look at the shell's scrollback; the full screen is full_pty.py's.
os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = os.path.abspath(sys.argv[1])
WRITFOLD = os.path.abspath(sys.argv[2])
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = tempfile.mkdtemp()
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


HOME = os.path.join(ROOT, 'home')
RUN_GH = calls('run', {'command': 'gh --version'})
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
STREAMS = [RUN_GH, TEXT, RUN_GH, TEXT, RUN_GH, TEXT]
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
    subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
    sys.exit(1)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if any(word in line for line in screen()):
            return
    fail(f'never showed: {word}')


put(f'{HOME}/.local/bin/gh', '#!/bin/sh\necho stand-in-gh-ran\n')
os.chmod(f'{HOME}/.local/bin/gh', 0o755)
FOLDER = os.path.realpath(f'{HOME}/.local/bin')
ADDED = f'{HOME}/.config/writfold/added-tool-roots'


def session(name):
    tmux('new-session', '-d', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
         f'HOME={HOME} PATH="{HOME}/.local/bin:$PATH" OPENAI_API_KEY={KEY} '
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


def ask(word):
    tmux('send-keys', '-l', word)
    tmux('send-keys', 'Enter')


session('s-roots')
ask('open the pull request')
first = given(2)
if 'the operator is being asked to show' not in first or FOLDER not in first:
    fail(f'the refusal does not say the operator is asked: {first!r}')
wait_for('enter sends No')
box = '\n'.join(screen())
for want in ('~/.local/bin, which commands cannot see', 'kept in ~/.config/writfold', 'folder'):
    if want not in box:
        fail(f'the box does not show {want!r}')
if os.path.exists(ADDED):
    fail('something was kept before an answer')
print('ok   the box names the folder and starts on No')
time.sleep(1.5)
tmux('send-keys', 'y')
time.sleep(0.5)
if os.path.exists(ADDED):
    fail('y alone said yes')
tmux('send-keys', 'Enter')
wait_for('~/.local/bin shown read-only in this project')
kept = open(ADDED).read()
if kept != f'{os.path.realpath(KB)}\t{FOLDER}\n':
    fail(f'kept: {kept!r}')
if run('git', 'status', '--porcelain', '--', '.writfold/harness.toml').strip():
    fail('the repository was edited')
print('ok   yes is kept in the operator\'s own state, not in the repository')
ask('again')
if 'stand-in-gh-ran' not in given(4):
    fail(f'the same command did not find gh: {given(4)!r}')
print('ok   the same command finds it, with no restart')
tmux('kill-session')
time.sleep(0.5)
session('s-roots-2')
ask('once more')
if 'stand-in-gh-ran' not in given(6):
    fail(f'a new session did not find gh: {given(6)!r}')
if any('enter sends' in line for line in screen()):
    fail('a new session asked again')
print('ok   a new session finds it without asking')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
print('roots: all ok')
