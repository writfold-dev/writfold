"""`/effort`, the slider, and `/model` with it, through tmux (#1375).

    python3 effort_pty.py path/to/writfold-agent path/to/writfold [--show]

The slider opens, moves, sets a level and closes with Esc. While a turn
runs it opens and closes without interrupting, and the turn's next request,
to the loopback provider, names the level set. The model's own effort is
`default` until a response reports it, and then stands in parentheses
(#1573). On a short terminal the words
stand in the track's place. `--show` prints the screens at 119x42 and at 60
columns. A second session then starts on the effort last set (#1382).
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
CALL = open(os.path.join(FIXTURES, 'call.sse'), 'r').read()
REQUESTS = []
CHOSEN = threading.Event()


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get('Content-Length', '0'))))
        REQUESTS.append(body)
        answered = 'function_call_output' in json.dumps(body)
        if not answered:
            CHOSEN.wait(timeout=60)
        data = TEXT if answered else CALL
        # A response to a request with no effort says which the model took.
        if not body.get('reasoning'):
            data = data.replace('"status":"completed"',
                                '"status":"completed","reasoning":{"effort":"medium"}')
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
    """The rows in sight, not the scrollback."""
    return tmux('capture-pane', '-p', '-t', 'one')


def fail(what):
    print('FAIL:', what)
    print(screen())
    for body in REQUESTS:
        print(body.get('model'), body.get('reasoning'))
    own_home.kill_server(SOCK)
    sys.exit(1)


def until(word, tries=120):
    for _ in range(tries):
        if word in screen():
            return
        time.sleep(0.25)
    fail(f'never showed: {word}')


def gone(word):
    for _ in range(40):
        if word not in screen():
            return
        time.sleep(0.25)
    fail(f'still shown: {word}')


def keys(*names):
    for name in names:
        tmux('send-keys', '-t', 'one', name)
        time.sleep(0.15)


def line(words):
    tmux('send-keys', '-t', 'one', '-l', words)
    time.sleep(0.2)
    keys('Enter')


def show(name):
    if SHOW:
        time.sleep(0.3)
        print(f'---- {name}')
        print(screen().rstrip())


def facts():
    return own_home.status_line(screen())


def bar(what, *words):
    """Wait until the status box says every one of `words`: the frame that
    brings one row may not have the next yet."""
    for _ in range(120):
        said = facts()
        if all(word in said for word in words):
            return
        time.sleep(0.25)
    fail(f'the status box does not {what}: {facts()}')


command = (f'HOME={ROOT}/home OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} '
           f'XDG_STATE_HOME={ROOT}/state "{AGENT}" --kb "{KB}" --model-id gpt-6.3-astra')
tmux('new-session', '-d', '-s', 'one', '-x', '119', '-y', '42', '-c', KB, 'sh', '-c',
     command + '; echo "exit=$?"; sleep 120')
until('esc esc rewind')
bar('name the mode and the model', 'auto asks beyond the work tree',
    'gpt-6.3-astra default')

# Open, move, and close with Esc: nothing is set.
line('/effort')
until('● default in use: no effort is sent')
until('enter set')
bar('name the keys of the slider', 'esc close enter set ←→ move')
keys('Right', 'Right', 'Right')
until('● default in use · ▼ high from the next request')
show('119x42, the cursor on high')
keys('Escape')
gone('Effort of')
if 'gpt-6.3-astra high' in facts():
    fail('Esc set an effort')
keys('C-c')

# Move and set.
line('/effort')
until('Effort of gpt-6.3-astra')
keys('Right', 'Right', 'Enter')
until('◆ effort medium · gpt-6.3-astra · from the next request')
gone('Effort of')
bar('name the effort', 'gpt-6.3-astra medium')
line('/thinking medium')
until('gpt-6.3-astra is already at effort medium')
line('/effort')
until('● medium in use')
show('119x42, opened on the level in use')
tmux('send-keys', '-t', 'one', '-l', 'x')
until('▼ xhigh from the next request')
keys('Left')
until('▼ high from the next request')
if '/effort x' in screen():
    fail('← did not take the letters out')
tmux('send-keys', '-t', 'one', '-l', 'q')
until('no level begins with q')
keys('Escape', 'C-c')

tmux('resize-window', '-t', 'one', '-x', '60', '-y', '42')
line('/effort')
until('Effort of gpt-6.3-astra')
keys('Right')
until('default  │  low      medium')
show('60 columns, the track')
keys('Escape', 'C-c')
tmux('resize-window', '-t', 'one', '-x', '119', '-y', '20')
line('/effort')
until(' default  │  low [medium] high  xhigh  max')
keys('Right')
until(' default  │  low ●medium [high] xhigh  max')
show('20 rows, the words')
keys('Escape', 'C-c')
tmux('resize-window', '-t', 'one', '-x', '119', '-y', '42')

# While a turn runs: it opens, Esc leaves the turn alone, and the turn's
# next request names the level set.
line('look at the limit')
for _ in range(120):
    if REQUESTS:
        break
    time.sleep(0.25)
line('/effort')
until('Effort of gpt-6.3-astra')
keys('Escape')
gone('Effort of')
keys('C-c')
time.sleep(0.5)
if 'interrupted' in screen():
    fail('Esc on the slider interrupted the turn')
line('/effort high')
until('◆ effort high · gpt-6.3-astra · from the next request')
CHOSEN.set()
for _ in range(120):
    if len(REQUESTS) >= 2:
        break
    time.sleep(0.25)
efforts = [(body.get('reasoning') or {}).get('effort') for body in REQUESTS]
if efforts[:2] != ['medium', 'high']:
    fail(f'the requests named {efforts}')

# `default`, and a word the model does not take.
line('/effort default')
until('◆ effort default · gpt-6.3-astra · from the next request')
line('/effort hgih')
until('does not take the effort hgih')

# `/model`: the list and the slider under it, on one screen.
tmux('send-keys', '-t', 'one', '-l', '/model ')
until('←→ effort')
bar('name the keys of the list', 'esc close enter set ↑↓ model ←→ effort ctrl+s subagents')
until('Effort of gpt-6.3-astra')
show('119x42, the models and the slider')
tmux('resize-window', '-t', 'one', '-x', '60', '-y', '42')
until('Effort of gpt-6.3-astra')
show('60 columns, the models and the slider')
tmux('resize-window', '-t', 'one', '-x', '119', '-y', '42')
keys('Down')
until('is not in use · ▼ default: no effort is sent')
show('119x42, another model')
# A short terminal: the marked model and its effort stay on the screen.
for columns, rows in (('80', '20'), ('60', '16')):
    tmux('resize-window', '-t', 'one', '-x', columns, '-y', rows)
    until('[default]')
    until('❯ gpt-6.2-sol')
    show(f'{columns}x{rows}, the models and the slider')
tmux('resize-window', '-t', 'one', '-x', '80', '-y', '7')
until('too short to choose here')
keys('Enter')
until('too short to choose here')
show('80x7, too short')
tmux('resize-window', '-t', 'one', '-x', '119', '-y', '42')
until('gpt-6.2-sol is not in use')
keys('Up', 'Right', 'Right')
until('▼ medium from the next request')
keys('Enter')
until('◆ effort medium · gpt-6.3-astra · from the next request')
gone('Effort of')
if KEY in screen():
    fail('the key is on the screen')

with open(f'{ROOT}/home/.config/writfold/efforts') as kept:
    if kept.read() != 'openai/gpt-6.3-astra medium\n':
        fail('the effort last set is not the one remembered')
# The server with it: a new one does not race the old one's end.
own_home.kill_server(SOCK)
time.sleep(0.5)
tmux('new-session', '-d', '-s', 'one', '-x', '119', '-y', '42', '-c', KB, 'sh', '-c',
     command + '; echo "exit=$?"; sleep 120')
until('esc esc rewind')
if 'gpt-6.3-astra medium' not in facts():
    fail(f'a new session does not start on the remembered effort: {facts()}')
line('/status')
until('effort medium (remembered)')

# The model's own: not known before a response, then named everywhere.
line('/effort default')
bar('say the default', 'gpt-6.3-astra default')
line('look again')
bar('name the effort the response reported', 'gpt-6.3-astra (medium)')
until('esc esc rewind')
line('/status')
until("effort medium (the model's own, as a response reported)")
line('/effort')
until('● default in use: no effort is sent, so medium')
until('low       (medium)      high')
show('119x42, the level default stands for')
keys('Escape', 'C-c')

own_home.kill_server(SOCK)
print('ok: /effort opens, moves, sets and closes; /model is one screen')
