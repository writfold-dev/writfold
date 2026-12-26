"""What the operator was shown of a goal holds (#1600), through tmux.

    python3 goal_shown_pty.py path/to/writfold-agent

An approval given between two turns is what a resume reads after the process
was killed, and so are an approval and a drop given inside a turn, once they
were shown. `/goal drop` and `/goal done` typed while a claim's box waits end
the goal and close the box: the call is answered and the turn goes on. Each
scene runs; exits 1 when one failed.
"""
import http.server
import json
import os
import re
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
    return call('ask', {'question': 'all four are merged', 'goal': True,
                        'options': [{'label': 'a', 'says': 'b'}, {'label': 'c', 'says': 'd'}]})


def says(words):
    """The recorded answer, with `words` for its own."""
    rows = []
    for event in TEXT.decode().split('\n\n'):
        head, _, data = event.partition('data: ')
        if not data:
            continue
        data = json.loads(data)
        if 'delta' in data:
            data['delta'] = words if data['delta'].startswith('Caf') else ''
        if 'text' in data:
            data['text'] = words
        rows.append(f'{head}data: {json.dumps(data)}\n\n')
    return ''.join(rows).encode()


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
    return ''.join(rows).encode()


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get('Content-Length', '0')))
        ASKED.append(body.decode())
        stream = ANSWERS.pop(0) if ANSWERS else TEXT
        if isinstance(stream, threading.Event):
            # Held until the script lets it go: a turn that stays at work.
            stream.wait(60)
            stream = TEXT
        if self.server.over:
            return
        # A turn the loop never saw at work has no closing row.
        time.sleep(0.3)
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(stream)))
        self.end_headers()
        try:
            self.wfile.write(stream)
        except OSError:
            # The process this answer was for was killed.
            pass

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.over = False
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


class Failed(Exception):
    """A scene's first failure ends that scene."""


FAILED = []


def fail(what):
    print(f'FAIL: {what}')
    print('\n'.join(row for row in shown().splitlines() if row.strip()))
    raise Failed(what)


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




def agent():
    """The agent's process, under the pane's shell."""
    pane = tmux('display-message', '-p', '-t', 'u', '#{pane_pid}').strip()
    return int(subprocess.check_output(['pgrep', '-P', pane], text=True).split()[0])


def killed():
    """The process dies at once: nothing of it runs again."""
    os.kill(agent(), 9)
    until(lambda: 'exit=' in shown(), 'the process is gone')
    own_home.kill_server(SOCK)


def scene(name, play):
    print(f'scene: {name}')
    held = threading.Event()
    try:
        play(held)
    except Failed as failed:
        FAILED.append(f'{name}: {failed}')
    finally:
        held.set()
        own_home.kill_server(SOCK)
        del ANSWERS[:]
        time.sleep(0.5)


def at_the_box(word, row, under):
    """The claim's box waits; ctrl+g gives the prompt the keys, and the goal
    is ended there. The box belongs to the goal: it closes with it."""
    def play(held):
        ANSWERS.extend([claim(), held])
        start(f's-box-{word}')
        line('/goal keep the door shut')
        box('Hold this session to a goal?')
        keys('Enter')
        box('Is the goal reached?')
        asked = len(ASKED)
        keys('C-g')
        until(lambda: 'keys go to the prompt' in shown(), 'ctrl+g gives the prompt the keys')
        # The box stands where the prompt's line is: what is typed is not seen.
        tmux('send-keys', '-t', 'u', '-l', f'/goal {word}')
        keys('Enter')
        until(lambda: f'{row}: keep the door shut' in screen() and under in screen(),
              f'/goal {word} at the prompt ends the goal')
        check(not goal_row(), 'its row leaves')
        until(lambda: 'Is the goal reached?' not in shown(), 'the claim\'s box closes with its goal')
        until(lambda: len(ASKED) == asked + 1, 'the call is answered, and the turn goes on')
        check('Goal still open' not in screen(), 'as a plain turn')
    return play


def approved_between_turns(held):
    ANSWERS.append(held)
    start('s-idle')
    line('/goal ship it')
    box('Hold this session to a goal?')
    keys('Enter')
    until(lambda: 'Goal set: ship it' in screen() and 'approved by you' in screen(),
          'the approval is shown')
    killed()
    start('s-idle')
    until(lambda: goal_row() and 'ship it' in goal_row()[0],
          'the resumed session holds the goal that was shown as approved')


def approved_in_a_turn(held):
    ANSWERS.append(held)
    start('s-set')
    line('look around')
    until(lambda: 'esc interrupt' in shown(), 'a turn is at work')
    line('/goal ship it')
    box('Hold this session to a goal?')
    keys('Enter')
    until(lambda: 'Goal set: ship it' in screen() and 'approved by you' in screen(),
          'the approval is shown')
    killed()
    asked = len(ASKED)
    start('s-set')
    until(lambda: goal_row() and 'ship it' in goal_row()[0],
          'the resumed session holds the goal that was shown as approved')
    check(len(ASKED) == asked, 'and starts nothing')


def dropped_in_a_turn(held):
    ANSWERS.extend([TEXT, TEXT, TEXT, held])
    start('s-drop')
    line('/goal fix the build')
    box('Hold this session to a goal?')
    keys('Enter')
    idle('Goal set: fix the build')
    line('look again')
    until(lambda: 'esc interrupt' in shown(), 'a turn is at work')
    line('/goal drop')
    until(lambda: 'Goal dropped: fix the build' in screen(), 'the drop is shown')
    killed()
    start('s-drop')
    time.sleep(2)
    check(not goal_row(), 'the resumed session holds no goal that was shown as dropped')


scene('an approval between two turns, then a kill', approved_between_turns)
scene('drop at the claim\'s box', at_the_box('drop', 'Goal dropped', 'by you'))
scene('done at the claim\'s box', at_the_box('done', 'Goal reached', 'you said so'))
scene('an approval in a turn, then a kill', approved_in_a_turn)
scene('a drop in a turn, then a kill', dropped_in_a_turn)
server.over = True
for failed in FAILED:
    print(f'FAILED  {failed}')
if FAILED:
    sys.exit(1)
print('shown: ok')
