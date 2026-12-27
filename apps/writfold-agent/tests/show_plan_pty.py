"""`/show-plan`, the plan on a screen of its own, through tmux (#1654).

    python3 show_plan_pty.py path/to/writfold-agent path/to/writfold [--show]

The screen opens while a turn runs and draws the run's plan from a real KB;
its keys move, open a record in the pager and come back, and write nothing
into the draft or the KB; a question of the agent's closes it, and the box
is there. Exits 1 on the first failure.
"""

import hashlib
import http.server
import json
import os
import subprocess
import sys
import threading
import time

import own_home

os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = own_home.binary(1)
WRITFOLD = own_home.binary(2)
SHOW = '--show' in sys.argv
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = own_home.folder()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'r').read()
ASK = threading.Event()
ASKED = []


def call(tool, given):
    """The recorded call, as one of `tool`."""
    args = json.dumps(given)
    rows = []
    for event in open(os.path.join(FIXTURES, 'call.sse')).read().split('\n\n'):
        head, _, data = event.partition('data: ')
        if not data or 'function_call_arguments.delta' in event:
            continue
        data = json.loads(data)
        if 'arguments' in data:
            data['arguments'] = args
        if data.get('item', {}).get('type') == 'function_call':
            data['item']['name'] = tool
            if data['item']['arguments']:
                data['item']['arguments'] = args
        rows.append(f'{head}data: {json.dumps(data)}\n\n')
    return ''.join(rows)


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        self.rfile.read(int(self.headers.get('Content-Length', '0')))
        ASKED.append(1)
        data = TEXT
        if len(ASKED) == 1:
            # A turn at work until the script has seen the screen.
            ASK.wait(timeout=90)
            data = call('ask', {'question': 'which default is right?',
                                'options': [{'label': 'a', 'says': 'three tries'},
                                            {'label': 'b', 'says': 'ten seconds'}]})
        data = data.encode()
        try:
            self.send_response(200)
            self.send_header('Content-Type', 'text/event-stream')
            self.send_header('Content-Length', str(len(data)))
            self.end_headers()
            self.wfile.write(data)
        except OSError:
            pass

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)


def run(*cmd):
    return subprocess.check_output(cmd, cwd=KB, text=True, stderr=subprocess.STDOUT)


os.makedirs(KB)
run('git', 'init', '-q', '-b', 'main')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/src/config.rs', 'pub const DEFAULT_MS: u64 = 5;\n')
put(f'{KB}/.writfold/gates/review.toml',
    'schema = "writfold-gate/1"\nid = "review"\nversion = 1\nclass = "attested"\n'
    'scope = ["src/**"]\n')
put(f'{KB}/.writfold/plans/change.toml',
    'schema = "writfold-plan/1"\nname = "change"\nsteps = ["research: review", "docs: review"]\n')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
run(WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo', '--task', 'review',
    '--note', 'start')
run(WRITFOLD, 'kb', 'plan', 'set', 'change')


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-t', 'one')


def fail(what):
    print('FAIL:', what)
    print(screen())
    own_home.kill_server(SOCK)
    sys.exit(1)


def until(word, tries=240):
    for _ in range(tries):
        if word in screen():
            return
        time.sleep(0.25)
    fail(f'never showed: {word}')


def gone(word):
    for _ in range(80):
        if word not in screen():
            return
        time.sleep(0.25)
    fail(f'still shown: {word}')


def keys(*names):
    for name in names:
        tmux('send-keys', '-t', 'one', name)
        time.sleep(0.2)


def line(words):
    tmux('send-keys', '-t', 'one', '-l', words)
    time.sleep(0.2)
    keys('Enter')


def show(name):
    if SHOW:
        time.sleep(0.3)
        print(f'---- {name}')
        print(screen().rstrip())


def kept():
    """Every file of the KB and of its Git directory's `writfold` folder."""
    found = {}
    for top in (f'{KB}/runs', f'{KB}/.git/writfold'):
        for folder, _, names in os.walk(top):
            for name in names:
                path = os.path.join(folder, name)
                if name.endswith(('.lock', '-shm', '-wal')):
                    continue
                with open(path, 'rb') as read:
                    found[path] = hashlib.sha256(read.read()).hexdigest()
    return found


command = (f'HOME={ROOT}/home OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} '
           f'XDG_STATE_HOME={ROOT}/state "{AGENT}" --kb "{KB}" --model-id gpt-6.3-astra')
tmux('new-session', '-d', '-s', 'one', '-x', '110', '-y', '36', '-c', KB, 'sh', '-c',
     command + '; echo "exit=$?"; sleep 120')
until('esc esc rewind')
line('where is the default said')
until('esc interrupt')
before = kept()

line('/show-plan')
until('step 1 of 2')
until('working · ')
until('owes 1 of 1 gates')
until('no statement yet')
show('opened while the turn runs')
# The keys move and read; the pager shows the step's record and comes back.
keys('Down', 'Up', 'Enter')
until('writfold-plan')
show('the record of the current step')
keys('q')
until('step 1 of 2')
keys('r', 'c', 'x', 'y')
until('working · ')
keys('Escape')
gone('Plan  change')
until('esc interrupt')
if 'xy' in screen():
    fail('a key of the screen reached the draft')
if kept() != before:
    fail(f'the screen wrote: {sorted(set(kept().items()) ^ set(before.items()))}')

# The row over the status line says where the plan is, turn or no turn.
until('plan  change   step 1 of 2 · research   owes 1 gate')
show('the row')

# Another process skips the step: the open screen says so within two
# seconds, and so does the row.
line('/show-plan')
until('step 1 of 2')
run(WRITFOLD, 'kb', 'plan', 'skip', '--reason', 'read already', '--by', 'you')
skipped = time.monotonic()
until('step 2 of 2')
if time.monotonic() - skipped > 4:
    fail('the screen was late to say the step was skipped')
until('research skipped, docs is next')
show('after another process skipped the step')

# A question closes the screen, and the box is there.
ASK.set()
until('which default is right?')
gone('“read already”')
show('the question')
until('plan  change   step 2 of 2 · docs')
keys('Escape')
own_home.kill_server(SOCK)
print('ok: the plan opened while a turn ran and a question closed it')
