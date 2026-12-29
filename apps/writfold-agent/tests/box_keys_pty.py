"""A box never takes a key that was meant for the prompt, through tmux.

    python3 box_keys_pty.py path/to/writfold-agent path/to/writfold

Against the loopback provider a box opens while the operator types, over a
draft, over an open list and over an empty prompt: a permission, the goal's
claim, the box of a goal, the first start's and the one of open. The witness
is on the disk: the file the approved edit changes, the goal's rows, the
file a yes writes. Each box answers once it has the keyboard: a second with
no key over an empty prompt, or ctrl+g. Exits 1 on the first failure.
"""
import http.server
import json
import os
import signal
import subprocess
import sys
import threading
import time

import own_home

os.environ['WRITFOLD_SCREEN'] = 'inline'
AGENT, WRITFOLD = own_home.binary(1), own_home.binary(2)
FIXTURES = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'src', 'provider', 'fixtures')
CALL = open(f'{FIXTURES}/call.sse').read()
TEXT = open(f'{FIXTURES}/text.sse', 'rb').read()
ROOT = own_home.folder()
KB, SOCK = f'{ROOT}/kb', f'{ROOT}/s.sock'
SRC = f'{KB}/src/config.rs'
OLD = 'fn wait() {\n    let ms = 5;\n    let tries = 3;\n}\n'
GO = threading.Event()
QUEUE, REQUESTS = [], []


def calls(*wanted):
    """The recorded call, once for each (tool, arguments)."""
    tool, args = wanted[0]
    rows = []
    for event in CALL.split('\n\n'):
        head, _, data = event.partition('data: ')
        if not data or 'function_call_arguments.delta' in event:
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


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        REQUESTS.append(self.rfile.read(int(self.headers.get('Content-Length', '0'))).decode())
        stream, held = QUEUE.pop(0) if QUEUE else (TEXT, False)
        if held:
            GO.wait(60)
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


def put(path, text, mode=0o644):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, 'w').write(text)
    os.chmod(path, mode)


def run(*cmd):
    return subprocess.check_output(cmd, cwd=KB, text=True, stderr=subprocess.STDOUT)


put(f'{KB}/inventory/assets/.gitkeep', '')
put(SRC, OLD)
put(f'{KB}/src/confine.rs', 'pub fn confine() {}\n')
run('git', 'init', '-q')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
RUN = next(word for word in run(WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo',
                                '--task', 'review', '--note', 'start').split() if word.startswith('run-'))


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p')


def history():
    return tmux('capture-pane', '-p', '-S', '-500')


def fail(what):
    print('FAIL:', what)
    print(screen())
    sys.exit(1)


def until(ok, what, seconds=30):
    end = time.monotonic() + seconds
    while not ok():
        if time.monotonic() > end:
            fail(f'never: {what}')
        time.sleep(0.02)


def check(ok, what):
    if not ok:
        fail(what)


def press(*keys, gap=0.08):
    """Keys as they are typed: a word is its letters."""
    for key in keys:
        if len(key) > 1 and key[0].isupper():
            tmux('send-keys', key)
            time.sleep(gap)
            continue
        for letter in key:
            tmux('send-keys', '-l', letter)
            time.sleep(gap)


def start(session, more='', env='', width=110):
    REQUESTS.clear()
    GO.clear()
    tmux('new-session', '-d', '-x', str(width), '-y', '46', '-c', KB, 'sh', '-c',
         f'{env} OPENAI_API_KEY=k OPENAI_BASE_URL={BASE} "{AGENT}" --kb "{KB}" --run {RUN} '
         f'--session {session} --model openai {more}; echo "exit=$?"; sleep 60')
    until(lambda: 'for commands' in screen() and '❯' in screen(), 'the prompt')
    time.sleep(0.5)


def over():
    tmux('kill-server')
    time.sleep(0.3)


def waits():
    return own_home.WAITS in screen()


def requested(count):
    until(lambda: len(REQUESTS) >= count, f'request {count}')


def edit(before, after):
    return calls(('edit', {'path': 'src/config.rs', 'before': before, 'after': after}))


CLAIM = calls(('ask', {'question': 'done', 'goal': True,
                       'options': [{'label': 'a', 'says': 'b'}, {'label': 'c', 'says': 'd'}]}))


class Permission:
    """An edit in confirm mode: a yes changes the file on the disk."""
    box = 'run this call, once'

    def opens(self, name):
        put(SRC, OLD)
        QUEUE[:] = [(calls(('read', {'path': 'src/config.rs'})), False),
                    (edit('    let ms = 5;', '    let ms = 50;'), True)]
        start(name, '--mode confirm')
        press('raise it', 'Enter')
        requested(2)

    def said_yes(self):
        return 'let ms = 50;' in open(SRC).read()

    def yes(self):
        press('Up')
        time.sleep(0.4)
        press('Enter')


class Claim(Permission):
    """The model says the goal is reached: a yes ends the goal."""
    box = 'Is the goal reached?'

    def opens(self, name):
        QUEUE[:] = [(CLAIM, True)]
        start(name)
        tmux('send-keys', '-l', '/goal merge it')
        time.sleep(0.4)
        press('Enter')
        until(lambda: 'Hold this session to a goal?' in screen(), 'the box of the goal')
        own_home.box_takes_keys(screen)
        press('Enter')
        requested(1)

    def said_yes(self):
        return 'Goal reached' in history()


def raised(case, draft, name):
    """The box, over `draft`, with nobody typing for longer than its second."""
    case.opens(name)
    time.sleep(0.4)
    if draft:
        tmux('send-keys', '-l', draft)
    time.sleep(1.4)
    GO.set()
    until(lambda: case.box in screen() and waits(), 'the box, which says how to answer')


def stands(case, what):
    time.sleep(1.4)
    check(not case.said_yes(), f'{what}: a key for the prompt said yes')
    check(case.box in screen(), f'{what}: the box is gone')


number = 0
for case in (Permission(), Claim()):
    kind = type(case).__name__.lower()
    # Every way in which a key once answered: what was typed before the box
    # came, the keys pressed after it, and what the prompt then holds.
    for draft, keys, left in (
        ('', ['yes', 'Enter'], None),
        ('', ['my ', 'Enter'], None),
        # Up brings the last prompt back, and Enter sends it.
        ('', ['Up', 'Enter'], ''),
        ('see @conf', ['Up', 'Enter'], 'see @src/conf'),
        ('see @conf', ['y', 'Enter'], None),
        ('half a', [' try', 'Enter'], None),
        ('/sta', ['1', 'Enter'], None),
    ):
        number += 1
        what = f'{kind}, {draft!r} then {keys}'
        raised(case, draft, f's{number}')
        check(waits(), f'{what}: the box does not say how to answer')
        press(*keys)
        stands(case, what)
        if left is not None:
            row = [row for row in screen().splitlines() if row.startswith('❯')][-1]
            check(row[2:].startswith(left), f'{what}: the prompt holds {row!r}')
        check(waits(), f'{what}: a pause gave the box the keyboard')
        press('C-g')
        until(lambda: not waits(), 'the box has the keyboard')
        case.yes()
        until(case.said_yes, f'{what}: a yes said to the box counts')
        over()
    print(f'ok   {kind}: no key for the prompt answers, and a yes to the box does')

# A thought in the middle of a sentence, longer than a second.
case = Permission()
raised(case, 'I would say', 's-pause')
time.sleep(1.5)
press(' yes')
time.sleep(1.5)
press(' to it')
stands(case, 'a pause')
check('I would say yes to it' in screen(), 'the sentence is not whole')
press('C-g')
until(lambda: not waits(), 'ctrl+g gives the box the keyboard')
check('I would say yes to it' not in screen(), 'the prompt stands under a box that has the keyboard')
press('C-g')
until(waits, 'ctrl+g gives it back')
check('I would say yes to it' in screen(), 'the draft was touched')
time.sleep(1.5)
check(waits(), 'a pause took what ctrl+g gave back')
over()
print('ok   a pause in a sentence gives the box nothing, and ctrl+g goes both ways')

# An answer over a draft, and Enter pressed twice: the draft is not sent.
case = Permission()
raised(case, 'half a', 's-doubled')
press('C-g')
until(lambda: not waits(), 'ctrl+g gives the box the keyboard')
press('Up')
time.sleep(0.4)
press('Enter', 'Enter', gap=0.15)
until(case.said_yes, 'the box is answered')
time.sleep(1.4)
rows = [row for row in screen().splitlines() if row.startswith('❯')]
check(rows[-1].startswith('❯ half a'), 'the second Enter sent the draft')
check(not any('half a' in body for body in REQUESTS), 'the draft went to the model')
check('that enter was taken for the box' in screen(), 'nothing says where the Enter went')
press('Enter')
until(lambda: any('half a' in body for body in REQUESTS), 'a later Enter sends it')
over()
print('ok   an Enter pressed twice on a box sends no draft')

# The reader of keys sleeps while no box stands, also once one was answered;
# the session beside it goes on.
def reads(session_pid):
    for task in os.listdir(f'/proc/{session_pid}/task'):
        with open(f'/proc/{session_pid}/task/{task}/status') as status:
            rows = status.read().splitlines()
        if rows[0].split()[1] == 'keys':
            return sum(int(row.split()[1]) for row in rows if 'ctxt_switches' in row)
    fail('no thread reads the keys')


def agent():
    return int(subprocess.check_output(['pgrep', '-n', '-f', f'^{AGENT} --kb {KB}'], text=True))


def by_key(case):
    press('Up')
    time.sleep(0.4)
    press('Enter')


def by_click(case):
    # The first click takes the row, the second says it.
    for _ in range(2):
        row = next(at for at, text in enumerate(screen().splitlines(), 1) if case.box in text)
        tmux('send-keys', '-l', f'\x1b[<0;8;{row}M\x1b[<0;8;{row}m')
        time.sleep(0.4)


# A draft stands, the box over it is answered, and nothing is pressed for ten
# seconds: the first key after that is an Enter, which is for the prompt.
for answers, shown in ((by_key, 'inline'), (by_key, 'full'), (by_click, 'full')):
    os.environ['WRITFOLD_SCREEN'] = shown
    case = Permission()
    raised(case, 'half a', f's-sleeps-{answers.__name__}-{shown}')
    press('C-g')
    until(lambda: not waits(), 'ctrl+g gives the box the keyboard')
    time.sleep(0.4)
    answers(case)
    until(case.said_yes, f'the box is answered, {answers.__name__}, {shown}')
    time.sleep(1.5)
    before = reads(agent())
    time.sleep(8.5)
    woke = reads(agent()) - before
    check(woke == 0, f'the reader of keys woke {woke} times in 8 s with no box')
    check(not any('half a' in body for body in REQUESTS), 'the draft went by itself')
    press('Enter')
    until(lambda: any('half a' in body for body in REQUESTS), 'an Enter long after the answer sends')
    over()
os.environ['WRITFOLD_SCREEN'] = 'inline'
print('ok   the reader of keys sleeps again once the box is answered, and its next Enter sends')

# The program is stopped, a key is pressed, and it goes on: nobody saw the box
# for its second, by whichever clock.
for held in ('Enter', '1'):
    case = Permission()
    raised(case, '', 's-stopped')
    pid = agent()
    os.kill(pid, signal.SIGSTOP)
    press(held)
    time.sleep(3)
    os.kill(pid, signal.SIGCONT)
    time.sleep(0.3)
    check(waits(), f'{held}: the box takes no key right after a pause')
    stands(case, f'{held} pressed while the program stood still')
    over()
print('ok   a key pressed while the program stood still answers nothing')

# Two boxes, one after the other: a yes pressed twice says one.
put(SRC, OLD)
QUEUE[:] = [(calls(('read', {'path': 'src/config.rs'})), False),
            (edit('    let ms = 5;', '    let ms = 50;'), False),
            (edit('    let tries = 3;', '    let tries = 30;'), False)]
start('s-two', '--mode confirm')
press('raise both', 'Enter')
until(lambda: 'let ms = 50;' in screen(), 'the first box')
own_home.box_takes_keys(screen)
press('yyy', gap=0.15)
until(lambda: 'let tries = 30;' in screen(), 'the second box')
time.sleep(1.4)
source = open(SRC).read()
check('let ms = 50;' in source and 'let tries = 3;' in source, f'one yes is one answer: {source}')
over()
print('ok   the next box begins its second anew')


# The box of a goal, which the operator asks for: Enter on it approves.
def goal_set():
    return 'Goal set' in history()


for keys, yes in ((['Enter'], True), (['y', 'Enter'], False)):
    start(f's-goal-{yes}')
    tmux('send-keys', '-l', '/goal merge it')
    time.sleep(0.4)
    press('Enter')
    if yes:
        until(lambda: 'Hold this session to a goal?' in screen(), 'the box of the goal')
        own_home.box_takes_keys(screen)
    press(*keys)
    if yes:
        until(goal_set, 'the goal is set')
    else:
        time.sleep(1.4)
        check(not goal_set() and 'Hold this session' in screen(), 'a prompt approved the goal')
    over()
print('ok   the box of a goal takes the Enter pressed on it, and no prompt')

# The first start's question, over a prompt being typed.
HOME = os.path.join(ROOT, 'home')
put(f'{HOME}/.local/bin/gh', '#!/bin/sh\necho stand-in\n', 0o755)
TRUST = [f'{HOME}/.config/writfold/{name}' for name in ('added-tool-roots', 'refused-tool-roots')]
QUEUE[:] = []
start('s-trust', env=f'HOME={HOME} XDG_CONFIG_HOME={HOME}/.config PATH="{HOME}/.local/bin:$PATH"')
if 'show nothing' not in screen():
    press('hm', 'BSpace', 'BSpace')
until(lambda: 'show nothing' in screen(), 'the first start\'s box')
press('y', 'Enter', 'Up', 'Enter')
time.sleep(1.4)
check(not any(map(os.path.exists, TRUST)), 'a prompt answered the first start\'s question')
check('show nothing' in screen() and waits(), 'its box is gone')
press('C-g')
until(lambda: not waits(), 'ctrl+g gives it the keyboard')
press('Up')
time.sleep(0.4)
press('Enter')
until(lambda: os.path.exists(TRUST[0]), 'a yes is kept')
over()
print('ok   the first start\'s box takes no key for the prompt')

# The box of open: a yes would turn the sandbox off.
start('s-open')
tmux('send-keys', '-l', '/mode open')
time.sleep(0.4)
press('Enter', 'yes', 'Up', 'Up', 'Enter', gap=0.03)
time.sleep(1.4)
check('OPEN: commands run as you' not in history(), 'a prompt turned the sandbox off')
over()
# Asked for, and it waits the full second all the same: then a yes counts.
for wait, yes in ((0.4, False), (None, True)):
    start(f's-open-{yes}')
    tmux('send-keys', '-l', '/mode open')
    time.sleep(0.4)
    press('Enter')
    until(lambda: 'Yes, for this session' in screen(), 'the box of open')
    if wait:
        time.sleep(wait)
    else:
        own_home.box_takes_keys(screen)
    press('1', 'Enter')
    time.sleep(1.4)
    check(('OPEN: commands run as you' in history()) == yes, f'open is not {yes}')
    over()
print('ok   the box of open takes no key for the prompt, nor one in its first second')

# The row that says how to answer, whole at every width.
for width in (60, 80, 120, 160):
    put(SRC, OLD)
    QUEUE[:] = [(calls(('read', {'path': 'src/config.rs'})), False),
                (edit('    let ms = 5;', '    let ms = 50;'), False)]
    start(f's-w{width}', '--mode confirm', width=width)
    press('raise it', 'Enter')
    until(lambda: 'run this call, once' in screen(), 'the box')
    press('a')
    time.sleep(0.4)
    rows = screen().splitlines()
    check('└─ ctrl+g to answer · keys go to the prompt' in rows, f'the row at {width}')
    check(any(row.startswith('❯ a') for row in rows), f'the prompt under the box at {width}')
    over()
print('ok   the row at 60 to 160 columns')
print('box keys: all ok')
