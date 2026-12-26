"""A goal holds the session (#1600), through tmux.

    python3 goal_pty.py path/to/writfold-agent

Set from the prompt line, a turn goes on past two early ends; no single key,
no paste and no typed word ends the goal; yes and drop do. A resume shows the
open goal and asks the provider nothing, and `--prompt` is not held. Exits 1
on the first failure.
"""
import http.server
import json
import os
import subprocess
import sys
import threading
import time

import own_home

AGENT = own_home.binary(1)
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = own_home.folder()
KB = os.path.join(ROOT, 'harbor')
SOCK = os.path.join(ROOT, 's.sock')
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
ANSWERS = []
ASKED = []


def claim():
    """The recorded call, as the model's claim of the goal."""
    args = json.dumps({'question': 'all four are merged', 'goal': True,
                       'options': [{'label': 'a', 'says': 'b'}, {'label': 'c', 'says': 'd'}]})
    rows = []
    for event in open(os.path.join(FIXTURES, 'call.sse')).read().split('\n\n'):
        head, _, data = event.partition('data: ')
        if not data or 'function_call_arguments.delta' in event:
            continue
        data = json.loads(data)
        if 'arguments' in data:
            data['arguments'] = args
        if data.get('item', {}).get('type') == 'function_call':
            data['item']['name'] = 'ask'
            if data['item']['arguments']:
                data['item']['arguments'] = args
        rows.append(f'{head}data: {json.dumps(data)}\n\n')
    return ''.join(rows).encode()


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get('Content-Length', '0')))
        ASKED.append(body.decode())
        stream = ANSWERS.pop(0) if ANSWERS else TEXT
        # A turn the loop never saw at work has no closing row.
        time.sleep(0.3)
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(stream)))
        self.end_headers()
        self.wfile.write(stream)

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
os.environ.update(OPENAI_API_KEY=KEY, TERM='xterm-256color',
                  OPENAI_BASE_URL=f'http://127.0.0.1:{server.server_address[1]}')
os.makedirs(os.path.join(KB, 'inventory', 'assets'))
subprocess.run(['git', '-C', KB, 'init', '-q'], check=True)


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen(history=True):
    return tmux('capture-pane', '-p', '-t', 'u', *(['-S', '-2000'] if history else []))


def shown():
    return screen(False)


def fail(what):
    print(f'FAIL: {what}')
    print(screen())
    own_home.kill_server(SOCK)
    sys.exit(1)


def until(ok, what):
    end = time.monotonic() + 30
    while not ok():
        if time.monotonic() > end:
            fail(what)
        time.sleep(0.05)
    print('ok  ', what)


def check(ok, what):
    if not ok:
        fail(what)
    print('ok  ', what)


def keys(*names):
    tmux('send-keys', '-t', 'u', *names)


def line(text):
    tmux('send-keys', '-t', 'u', '-l', text)
    until(lambda: text in shown(), f'typed: {text}')
    keys('Enter')


def count(text):
    return screen().count(text)


def idle(after):
    """The turn whose rows follow the last `after` ended with the goal open."""
    until(lambda: after in screen() and 'a prompt goes on' in screen().rsplit(after, 1)[1]
          and 'esc interrupt' not in shown(), f'the turn after {after!r} ended with the goal open')


def start(session, width=110):
    tmux('new-session', '-d', '-s', 'u', '-x', str(width), '-y', '50', '-c', KB, 'sh', '-c',
         f'"{AGENT}" --kb "{KB}" --session {session} --model openai; echo "exit=$?"; sleep 120')
    until(lambda: 'esc esc' in shown() or '❯' in shown(), 'at the prompt')


def box(what):
    until(lambda: what in shown(), f'the box: {what}')
    time.sleep(1.5)


def goal_row():
    return [row for row in shown().splitlines() if row.startswith('  goal  ') and row[8:9] != ' ']


start('s-goal')
line('/goal merge all four')
box('Hold this session to a goal?')
keys('Escape')
until(lambda: 'Hold this session' not in shown(), 'esc opens nothing')
check(not ASKED and not goal_row(), 'and asks nothing')

# Set, two early ends, a claim; Enter alone says no.
ANSWERS.extend([TEXT, TEXT, claim(), TEXT])
line('/goal merge all four')
box('Hold this session to a goal?')
check('when you say so: the agent can only ask you' in shown(), 'what reaches it')
check('a turn goes on past 2 early ends' in shown(), 'the bound of this step')
keys('Enter')
box('Is the goal reached?')
check('Goal set: merge all four' in screen() and 'approved by you' in screen(), 'the set rows')
check('Work until the goal is reached: merge all four' in screen(), 'the approval\'s prompt')
check('early end 1 of 2' in screen() and 'early end 2 of 2' in screen(), 'two early ends')
check('did not ask you whether the goal is reached' in screen(), 'and why')
check(len(goal_row()) == 1, 'the goal has its row')
check('❯ 2  No, go on' in shown() and 'No, because' in shown(), 'the box opens on No')
keys('Enter')
idle('Work until the goal is reached')
check('Goal reached' not in screen() and goal_row(), 'enter alone leaves the goal open')
check('Ended with the goal open' in screen(), 'the closing row')

# A side question; `1` only moves, a paste answers nothing, typed words are a no.
ANSWERS.extend([TEXT, TEXT, claim()])
line('which of them touches the docs?')
box('Is the goal reached?')
keys('-l', '1')
time.sleep(1.5)
until(lambda: '❯ 1  Yes, it is reached' in shown(), '1 moves to the yes')
check('Is the goal reached?' in shown() and 'Goal reached' not in screen(), '1 alone ends nothing')
tmux('set-buffer', '1\n')
tmux('paste-buffer', '-p', '-t', 'u')
time.sleep(1.5)
check('Goal reached' not in screen() and goal_row(), 'a paste ends nothing')
ANSWERS.append(claim())
keys('-l', '3')
keys('-l', 'yes')
until(lambda: 'yes█' in shown(), 'the typed row holds the words')
keys('Enter')
box('Is the goal reached?')
until(lambda: any('no, and wrote: yes' in body for body in ASKED), 'the model reads a no')
check('Goal reached' not in screen(), 'a typed yes ends nothing')
keys('Escape')
idle('which of them')
check(goal_row(), 'esc leaves the goal open')

# Claimed again: `1` then Enter.
keys('C-u')
ANSWERS.extend([claim(), TEXT])
line('look again')
box('Is the goal reached?')
keys('-l', '1')
time.sleep(1.5)
keys('Enter')
until(lambda: 'Goal reached: merge all four' in screen(), 'yes ends the goal')
check('you said so' in screen(), 'by whom')
until(lambda: not goal_row() and 'esc interrupt' not in shown(), 'its row leaves')

# A second goal, what /goal says, and drop.
ANSWERS.extend([TEXT, TEXT, TEXT])
line('/goal fix the build')
box('Hold this session to a goal?')
keys('Enter')
idle('Goal set: fix the build')
asked = len(ASKED)
line('/goal')
until(lambda: 'this session is held to a goal' in screen(), '/goal shows it')
check('early end 2 of 2 in this turn' in screen(), 'the count')
line('/goal another one')
until(lambda: 'a goal is open: fix the build' in screen(), 'one goal at a time')
line('/goal more 100')
until(lambda: 'comes later' in screen(), 'the words of later steps')
check(len(ASKED) == asked, '/goal costs no request')
line('/goal drop')
until(lambda: 'Goal dropped: fix the build' in screen(), 'drop')
until(lambda: not goal_row(), 'no row after it')

# Open again, leave, and resume: shown, and nothing is asked.
ANSWERS.extend([TEXT, TEXT, TEXT])
line('/goal until "false"')
box('Hold this session to a goal?')
check('when this exits 0 as the agent' in shown() and '$ false' in shown(), 'a command, whole')
keys('Enter')
idle('Goal set: false')
check('false has not been run since the goal was set' in screen(), 'what is missing')
tmux('resize-window', '-t', 'u', '-x', '59')
until(lambda: not goal_row(), 'no row below 60 columns')
tmux('resize-window', '-t', 'u', '-x', '110')
until(lambda: goal_row(), 'and it comes back')
line('/quit')
until(lambda: 'exit=3' in shown(), 'it leaves, unsettled as the turn was')
own_home.kill_server(SOCK)
asked = len(ASKED)
start('s-goal')
until(lambda: goal_row() == ['  goal  false'] or (goal_row() and 'false' in goal_row()[0]),
      'the resumed session shows the goal')
time.sleep(2)
check(len(ASKED) == asked, 'and starts nothing')
line('/quit')
until(lambda: 'exit=' in shown(), 'it leaves again')
own_home.kill_server(SOCK)

# With nobody there it is not held.
asked = len(ASKED)
done = subprocess.run([AGENT, '--kb', KB, '--session', 's-once', '--model', 'openai',
                       '--prompt', '/goal merge and hold'], cwd=KB, capture_output=True, text=True,
                      timeout=60)
if done.returncode != 0 or len(ASKED) != asked + 1:
    print('FAIL: --prompt is not held', done.returncode, len(ASKED) - asked,
          done.stdout[-900:], done.stderr[-600:])
    sys.exit(1)
if 'Goal still open' in done.stdout or 'out of requests' in done.stdout:
    print('FAIL: --prompt ran past its end', done.stdout[-900:])
    sys.exit(1)
print('ok   --prompt is not held')
