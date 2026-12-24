"""`/model` while a turn runs, through tmux (#973).

    python3 model_pty.py path/to/writfold-agent path/to/writfold

The main agent spawns two children on the loopback provider. While their
first requests are out the operator names another model and an effort. The
children's next requests still name the model they started with; the main
agent's next request, in the same turn, names the new one, and the journal
has the choice before that turn's next usage. An effort no provider names is
refused at once and `--force` sends it, and a request the provider refuses
ends `failed`, not stopped. Exits 1 on the first failure.
"""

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
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = own_home.folder()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
SPAWNS = open(os.path.join(FIXTURES, 'two_spawns.sse'), 'r').read()
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'r').read()
CALL = open(os.path.join(FIXTURES, 'call.sse'), 'r').read()
PROMPT = 'split the work between two'
REQUESTS = []
CHOSEN = threading.Event()
REFUSE = threading.Event()


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get('Content-Length', '0'))))
        text = json.dumps(body)
        main = PROMPT in text
        answered = 'function_call_output' in text
        REQUESTS.append(('main' if main else 'child', answered, body))
        if REFUSE.is_set():
            self.answer(400, 'application/json', json.dumps(
                {'error': {'message': 'that effort is not supported'}}))
            return
        if main:
            stream = TEXT if answered else SPAWNS
        else:
            CHOSEN.wait(timeout=60)
            stream = TEXT if answered else CALL
        self.answer(200, 'text/event-stream', stream)

    def answer(self, status, kind, text):
        data = text.encode()
        try:
            self.send_response(status)
            self.send_header('Content-Type', kind)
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
run('git', 'init', '-q', '-b', 'fix/limit')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/src/config.rs', 'pub const DEFAULT_MS: u64 = 5;\n')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
run(WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo', '--task', 'review',
    '--note', 'start')


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-S', '-200', '-t', 'one')


def fail(what):
    print('FAIL:', what)
    print(screen())
    for who, answered, body in REQUESTS:
        print(who, answered, body.get('model'), body.get('reasoning'))
    subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
    sys.exit(1)


def until(word, tries=120):
    for _ in range(tries):
        if word in screen():
            return
        time.sleep(0.25)
    fail(f'never showed: {word}')


def asked(count):
    for _ in range(120):
        if len(REQUESTS) >= count:
            return
        time.sleep(0.25)
    fail(f'only {len(REQUESTS)} requests, not {count}')


def line(words):
    tmux('send-keys', '-t', 'one', '-l', words)
    time.sleep(0.2)
    tmux('send-keys', '-t', 'one', 'Enter')


def facts():
    return next((row for row in reversed(screen().splitlines()) if row.startswith('│  ')), '')


def journal():
    folder = f'{KB}/.git/writfold/journal'
    name = next(name for name in sorted(os.listdir(folder)) if name.endswith('.jsonl'))
    return open(os.path.join(folder, name)).read().splitlines()


def named(who, answered):
    return [(body['model'], (body.get('reasoning') or {}).get('effort'))
            for kind, done, body in REQUESTS if kind == who and done == answered]


command = (f'HOME={ROOT}/home OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} '
           f'XDG_STATE_HOME={ROOT}/state "{AGENT}" --kb "{KB}" --model-id first-model')
tmux('new-session', '-d', '-s', 'one', '-x', '120', '-y', '50', '-c', KB, 'sh', '-c',
     command + '; echo "exit=$?"; sleep 120')

until('│  auto · asks beyond the work tree · first-model')
line(PROMPT)
asked(3)
line('/model second-model low')
until('model second-model · effort low · from the next request')
CHOSEN.set()
asked(6)
until('done')
if named('child', False) != [('first-model', None)] * 2 or \
        named('child', True) != [('first-model', None)] * 2:
    fail('a running child did not keep its model')
if named('main', True) != [('second-model', 'low')]:
    fail('the main agent did not use the choice in the same turn')
rows = journal()
chose = next(i for i, row in enumerate(rows) if '"model":{' in row)
ended = next(i for i, row in enumerate(rows) if '"done":0' in row and i > chose)
if not any('"usage"' in row for row in rows[chose:ended]):
    fail('the journal has the choice after the turn')
if 'effort low' not in facts():
    fail(f'the status box does not show the effort: {facts()}')

line('/model second-model ludicrous')
until('does not take the effort ludicrous')
if 'ludicrous' in facts() or any('ludicrous' in row for row in journal()):
    fail('a refused effort was set')
line('/model second-model ludicrous --force')
until('model second-model · effort ludicrous · from the next request')

REFUSE.set()
before = len(REQUESTS)
line('go on')
asked(before + 1)
until('the model\'s response failed')
time.sleep(1)
last = next((row for row in reversed(screen().splitlines()) if row.startswith('╰─')), '')
if 'failed' not in last or 'stopped' in last or 'interrupted' in last:
    fail(f'a refused request reads: {last}')
if KEY in screen():
    fail('the key is on the screen')

subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
print('ok: the model named while a turn runs')
