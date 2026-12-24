"""A long command and escape bytes, through tmux (#1310, #1315).

    python3 head_pty.py path/to/writfold-agent path/to/writfold

The model runs a command of 45 lines that holds an escape byte and prints a
title change and a colour, then asks for one that the operator refuses. The
transcript shows each as its first line and a count, Ctrl+O shows the
command whole, and no byte of either reaches the terminal as one it would
act on. Exits 1 on the first failure.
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



def script(first, mark):
    lines = [first] + [f'echo {mark} {at}' for at in range(1, 45)]
    lines[1] = "printf '\\033]0;PWNED\\007\\033[35mtinted\\n\\ttabbed\\n'"
    lines[2] = '# \x1b]0;PWNED\x07 \u202e'
    return '\n'.join(lines)


RUN = {'command': script('echo first-of-run', 'ran')}
DENIED = {'command': script('echo \x1b[35mfirst-of-denied', 'denied'), 'write': True}
STREAMS = [calls('run', RUN), calls('run', DENIED),
           open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()]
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
RUN_ID = next(word for word in out.split() if word.startswith('run-'))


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


tmux('new-session', '-d', '-x', '80', '-y', '40', '-c', KB, 'sh', '-c',
     f'OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
     f'"{AGENT}" --kb "{KB}" --run {RUN_ID} --session s-head --model openai; '
     'echo "exit=$?"; sleep 120')
PIPE = os.path.join(ROOT, 'bytes')
tmux('pipe-pane', '-o', f'cat >> "{PIPE}"')
time.sleep(1.2)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if any(word in line for line in screen()):
            return
    fail(f'never showed: {word}')


tmux('send-keys', 'BTab')
wait_for('confirm')
tmux('send-keys', '-l', 'run the script')
tmux('send-keys', 'Enter')
# Each call asks in confirm mode: the first is allowed, the second not.
wait_for('run this call, once')
time.sleep(0.8)  # a box takes no key at first
tmux('send-keys', 'y')
wait_for('first-of-denied')
time.sleep(0.8)
tmux('send-keys', 'n')
wait_for('open.')
shown = '\n'.join(screen())
for want in ('Run(echo first-of-run)', 'Run(echo \\x1b[35mfirst-of-denied)', '44 more lines \u00b7 Ctrl+O'):
    if want not in shown:
        fail(f'the transcript does not show {want!r}')
if shown.count('44 more lines') < 2 or 'echo ran 30' in shown or 'echo denied 30' in shown:
    fail('a head is not folded')
print('ok   a command that ran and one refused are a line and a count')
tmux('send-keys', 'C-o')
tmux('send-keys', 'g')
wait_for('echo ran 3')
tmux('send-keys', 'G')
wait_for('echo denied 44')
tmux('send-keys', 'q')
print('ok   Ctrl+O shows the command whole')
time.sleep(0.6)
painted = open(PIPE, 'rb').read()
for bad in (b'\x1b]0;PWNED', b'\x1b[35m', '\u202e'.encode(), '\ufdd0'.encode(), '\ufdd3'.encode()):
    if bad in painted:
        fail(f'the terminal was sent {bad!r}')
if b'PWNED' not in painted:
    fail('the bytes were not drawn as text either')
print('ok   no byte of the command or its output is one the terminal acts on')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
print('head: all ok')
