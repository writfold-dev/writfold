"""One scripted session in open, through tmux (#1350): no box, no refusal.

    python3 open_pty.py path/to/writfold-agent path/to/writfold

The operator's home has no `[web]`, no `[model] children` and a program
under it that the first start would ask about; the project declares tool
roots nobody accepted and a gate with no `outputs`. In open the model reads,
searches, edits and creates beyond the work tree, runs a command, fetches a
page, runs the gate and starts a child on a model on no list, which loads a
skill that names a plan: it holds no right to change the plan and still gets
the skill. No box is ever drawn and no result is a refusal or an error.
Exits 1 on the first failure.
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


HOME = os.path.join(ROOT, 'home')
BEYOND = os.path.join(ROOT, 'beyond')
THERE = os.path.join(BEYOND, 'there.txt')
NEW = os.path.join(BEYOND, 'made', 'new.txt')
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
REQUESTS = []
CHILD = []
STEPS = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        body = self.rfile.read(length).decode()
        if json.loads(body)['model'] == 'huge':
            CHILD.append(body)
            first = len(CHILD) == 1
            stream = calls('skill', {'id': 'review'}) if first else TEXT
            return self.answer(stream, 'text/event-stream')
        REQUESTS.append(body)
        at = len(REQUESTS) - 1
        stream = calls(*STEPS[at][:2]) if at < len(STEPS) else TEXT
        self.answer(stream, 'text/event-stream')

    def do_GET(self):
        if self.path != '/page':
            return self.send_error(404)
        self.answer(b'<html><body>the page</body></html>', 'text/html')

    def answer(self, body, kind):
        self.send_response(200)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'

# Each call, and what its result has to say.
STEPS += [
    ('read', {'path': THERE}, 'the first line'),
    ('edit', {'path': THERE, 'before': 'the first line', 'after': 'the changed line'}, 'changed'),
    ('edit', {'path': NEW, 'create': 'made\n'}, 'created'),
    ('search', {'pattern': 'changed', 'path': BEYOND}, f'{THERE}#L1'),
    ('run', {'command': 'echo ran'}, 'ran outside the sandbox'),
    ('web', {'url': f'{BASE}/page'}, 'the page'),
    ('kb', {'line': 'gate run plain'}, 'no outputs were declared'),
    ('spawn', {'name': 'scout', 'prompt': 'look', 'model': 'huge'}, 'agent=scout'),
]


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)


def run(*cmd, cwd=KB):
    return subprocess.check_output(cmd, cwd=cwd, text=True, stderr=subprocess.STDOUT)


put(THERE, 'the first line\n')
put(f'{HOME}/.cargo/bin/cargo', '#!/bin/sh\n')
os.chmod(f'{HOME}/.cargo/bin/cargo', 0o755)
put(f'{HOME}/.tools/bin/tool', '')
os.makedirs(KB)
run('git', 'init', '-q')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/Cargo.toml', '')
put(f'{KB}/src/config.rs', 'pub const DEFAULT_MS: u64 = 5;\n')
put(f'{KB}/.writfold/harness.toml', 'schema = "writfold-harness/1"\n[run]\ntools = ["~/.tools"]\n')
put(f'{KB}/.writfold/gates/plain.toml',
    'schema = "writfold-gate/1"\nid = "plain"\nversion = 1\nclass = "mechanical"\n'
    'argv = ["true"]\ntimeout_seconds = 30\nscope = ["src/config.rs"]\n')
put(f'{KB}/.writfold/skills/review.toml',
    'schema = "writfold-skill/1"\nid = "review"\nplan = "rev"\ninstructions = "Read the diff.\\n"\n')
put(f'{KB}/.writfold/plans/rev.toml', 'schema = "writfold-plan/1"\nname = "rev"\nsteps = ["look:"]\n')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
out = subprocess.check_output([WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo',
                               '--task', 'review', '--note', 'start'], cwd=KB, text=True)
RUN = next(word for word in out.split() if word.startswith('run-'))


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return '\n'.join(tmux('capture-pane', '-p', '-S', '-500').splitlines())


def fail(what):
    print('FAIL:', what)
    print(screen())
    own_home.kill_server(SOCK)
    sys.exit(1)


def no_box():
    for sign in ('enter sends', '1. Yes', '3. No'):
        if sign in screen():
            fail(f'a box was drawn: {sign!r}')


def result(at):
    """The result of the call of step `at`, which the next request carries."""
    for _ in range(120):
        no_box()
        if len(REQUESTS) > at + 1:
            items = json.loads(REQUESTS[at + 1])['input']
            return [str(item['output']) for item in items if item.get('type') == 'function_call_output'][-1]
        time.sleep(0.25)
    fail(f'no result of {STEPS[at][0]}')


tmux('new-session', '-d', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
     f'HOME={HOME} PATH="{HOME}/.cargo/bin:$PATH" OPENAI_API_KEY={KEY} '
     f'OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-open --model openai --open; '
     'echo "exit=$?"; sleep 120')
for _ in range(80):
    if 'OPEN' in screen():
        break
    time.sleep(0.25)
else:
    fail('the session did not start in open')
# Long enough for the first start to have looked for what it would ask.
time.sleep(1.5)
no_box()
tmux('send-keys', '-l', 'go')
time.sleep(0.3)
tmux('send-keys', 'Enter')
for at, (tool, _, want) in enumerate(STEPS):
    got = result(at)
    if want not in got or got.startswith(('error', 'refused')) or '✗ refused' in got:
        fail(f'{tool}: {got!r}')
    print(f'ok   {tool}: no box, no refusal')
for _ in range(120):
    no_box()
    if len(CHILD) > 1:
        break
    time.sleep(0.25)
else:
    fail('the child never asked its model again after loading the skill')
loaded = [str(item['output']) for item in json.loads(CHILD[1])['input']
          if item.get('type') == 'function_call_output'][-1]
if 'Read the diff.' not in loaded or 'not spliced' not in loaded or 'not run' in loaded:
    fail(f'the child\'s skill: {loaded!r}')
print('ok   a child without the plan right loads a skill that names a plan')
if open(THERE).read() != 'the changed line\n' or open(NEW).read() != 'made\n':
    fail('the files beyond the tree are not as written')
time.sleep(1.0)
no_box()
print('ok   no box at any time')
own_home.kill_server(SOCK)
server.shutdown()
print('open: all ok')
