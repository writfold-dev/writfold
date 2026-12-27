"""`/usage` as a screen (#961), through tmux, on the full screen and inline.

    python3 usage_pty.py path/to/writfold-agent path/to/writfold

`/usage` and `/cost` open the screen. Keys typed on it reach nothing. Esc
gives back the screen as it was, byte for byte. A resize lays it out again
and it scrolls. A request that needs the operator closes it and shows its
box. The requests of a session are byte for byte the same with and without
it, and `--prompt /usage` prints the same rows without a terminal. No key
or part of one is on the screen. Each response adds a line to the record of
use (#883), which holds no key, path, branch, session or prompt;
`usage_record_pty.py` turns that record off and makes it unwritable. Exits 1
on the first failure.
"""
import fcntl
import http.server
import json
import os
import shutil
import struct
import subprocess
import sys
import termios
import threading
import time

import own_home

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


TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
RUN_CALL = calls('run', {'command': 'echo never', 'write': True})
REQUESTS = []
# What the next request is answered with, and what it waits for.
ANSWERS = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append(self.rfile.read(length).decode())
        stream, gate = ANSWERS.pop(0) if ANSWERS else (TEXT, None)
        if gate is not None:
            gate.wait(60)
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
run('git', 'init', '-q', '-b', 'BRANCH-SENTINEL')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/src/config.rs', 'pub const DEFAULT_MS: u64 = 5;\n')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
out = subprocess.check_output([WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo',
                               '--task', 'review', '--note', 'start'], cwd=KB, text=True)
RUN = next(word for word in out.split() if word.startswith('run-'))
PRISTINE = os.path.join(ROOT, 'pristine')
shutil.copytree(KB, PRISTINE, symlinks=True)


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-t', 'u').splitlines()


def painted():
    """The screen with its colours, as bytes to compare."""
    return tmux('capture-pane', '-p', '-e', '-t', 'u')


def unread():
    """Bytes the terminal holds that the program has not read (#1500)."""
    path = tmux('display-message', '-p', '-t', 'u', '#{pane_tty}').strip()
    tty = os.open(path, os.O_RDONLY | os.O_NOCTTY)
    try:
        return struct.unpack('i', fcntl.ioctl(tty, termios.FIONREAD, bytes(4)))[0]
    finally:
        os.close(tty)


def fail(what):
    print('FAIL:', what)
    print('\n'.join(screen()))
    print('unread input bytes:', unread())
    if in_prompt('/'):
        # A command still stands in the prompt: was its Enter late, or lost?
        time.sleep(10)
        print('10 s later:')
        print('\n'.join(screen()))
    own_home.kill_server(SOCK)
    sys.exit(1)


def expect(ok, what):
    if not ok:
        fail(what)
    print('ok  ', what)


def has(word):
    return any(word in line for line in screen())


def until(ok, what, seconds=30):
    """Wait for what the screen or the provider has to show; no pause stands
    for work the program has not done yet."""
    end = time.monotonic() + seconds
    while not ok():
        if time.monotonic() > end:
            fail(what)
        time.sleep(0.05)


def wait_for(word):
    until(lambda: has(word), f'never showed: {word}')


def gone(word):
    until(lambda: not has(word), f'still showing: {word}')


def settled():
    """The screen once it stops changing."""
    last = painted()
    for _ in range(40):
        time.sleep(0.5)
        now = painted()
        if now == last:
            return now
        last = now
    fail('the screen never settled')


def send(*names):
    for name in names:
        tmux('send-keys', '-t', 'u', name)


def keys(*names):
    """Keys that each change the screen; the next is sent once one has."""
    for name in names:
        before = painted()
        send(name)
        until(lambda: painted() != before, f'{name} changed nothing')


def in_prompt(words):
    return any(row.startswith('❯') and words in row for row in screen())


def text(words):
    tmux('send-keys', '-t', 'u', '-l', words)
    until(lambda: in_prompt(words), f'the prompt never held {words}')


def line(words):
    """Enter only once the prompt holds the line."""
    text(words)
    send('Enter')


def asked(count):
    until(lambda: len(REQUESTS) >= count, f'request {count} never came')


STATE = f'{ROOT}/state'
ENV = f'HOME={ROOT}/home OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE}'
MINE = f'{ROOT}/home/.config/writfold/harness.toml'


def turn_over(replies):
    """The session has that many replies and no turn runs: a `ctrl+d` while
    one runs leaves nothing."""
    until(lambda: sum('is open.' in row for row in screen()) >= replies
          and own_home.idle('\n'.join(screen())), f'reply {replies} never ended')


def to_session():
    """The screen opens on the Overview; `2` is this session."""
    wait_for('❯ Overview')
    keys('2')
    wait_for('❯ Session')


def session(mode, look, state=STATE):
    """One session of two prompts, the second of which raises a box, in the
    KB as it was made; with `look`, `/usage` is opened and used all along
    the way."""
    name = f's-{mode}'
    shutil.rmtree(KB)
    shutil.copytree(PRISTINE, KB, symlinks=True)
    inline = 'WRITFOLD_SCREEN=inline' if mode == 'inline' else ''
    start = len(REQUESTS)
    command = (f'{ENV} XDG_STATE_HOME={state} {inline} "{AGENT}" --kb "{KB}" --run {RUN} --session {name} '
               '--model openai; echo "exit=$?"; sleep 120')
    tmux('new-session', '-d', '-s', 'u', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c', command)
    wait_for('esc esc rewind')
    keys('BTab')
    keys('BTab')
    wait_for('confirm  asks before every change')
    if look:
        line('/usage')
        to_session()
        expect(has('no request yet this session'), f'{mode}: before a request it keeps its shape')
        keys('q')
        gone('❯ Session')
    line('how is the door')
    asked(start + 1)
    turn_over(1)
    if look:
        before = settled()
        line('/usage')
        wait_for('❯ Overview')
        wait_for('Activity')
        if os.path.exists(MINE):
            wait_for('The record is off')
        elif state == STATE:
            wait_for('the record began today')
            expect(has('By model') and has('This session'), f'{mode}: the page has its sections')
            keys('3')
            wait_for('kept in')
            expect(has('gpt-') and has('not counted'), f'{mode}: the record by model')
        send('1')  # already there when `3` was not looked at
        keys('Right')
        wait_for('❯ Session')
        wait_for('usage · session')
        expect(has('This session') and has('tokens in') and has('120') and has('reported'),
               f'{mode}: the screen shows what the provider reported')
        expect(has('OpenAI · API key') and not has('PTY-SENTINEL') and not has('sk-test'),
               f'{mode}: it names the sign-in and no key')
        frame = painted()
        tmux('send-keys', '-t', 'u', '-l', 'hello x')
        send('Up', 'Down', 'Enter', 'C-o', 'C-d')
        # The one pause: nothing shows that a key which does nothing has
        # been read.
        time.sleep(1)
        expect(painted() == frame, f'{mode}: no other key does anything')
        keys('Escape')
        gone('❯ Session')
        expect(settled() == before, f'{mode}: Esc gives the screen back byte for byte')
        line('/cost')
        to_session()
        tmux('resize-window', '-t', 'u', '-x', '60', '-y', '12')
        wait_for('rows 1–9 of')
        keys('G')
        wait_for('OpenAI · API key')
        expect(has('❯ Session') and not has('Context'), f'{mode}: resized, it scrolls under its tab row')
        keys('g')
        wait_for('Context')
        tmux('resize-window', '-t', 'u', '-x', '110', '-y', '40')
        wait_for('usage · session')
        keys('C-c')
        gone('❯ Session')
        wait_for('confirm  asks before every change')
    gate = threading.Event()
    ANSWERS.append((RUN_CALL, gate))
    line('run it')
    asked(start + 2)
    if look:
        line('/usage')
        to_session()
    gate.set()
    wait_for('wants to change the work tree')
    if look:
        expect(not has('❯ Session'), f'{mode}: a box closes the screen and is shown')
    wait_for('n no')  # its keys are named once it takes them
    send('n', 'Enter')  # the box takes both; the turn's next request shows it
    asked(start + 3)
    turn_over(2)
    if look:
        line('/usage')
        wait_for('❯ Overview')
        if state != STATE:
            wait_for('days  not recorded')
        to_session()
        expect(has('main') and has(' 3 '), f'{mode}: it counts the three requests')
        expect(has('days  not recorded') == (state != STATE),
               f'{mode}: it says when the record cannot be written, and only then')
        keys('Escape')
        gone('❯ Session')
    keys('C-d')
    wait_for('exit=0') if mode == 'inline' else wait_for(f'--resume {name}')
    own_home.kill_server(SOCK)
    return REQUESTS[start:]


def recorded():
    """The record of use: its lines after the header of each file."""
    folder = f'{STATE}/writfold/usage'
    rows = []
    for name in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
        head, *rest = open(f'{folder}/{name}').read().splitlines()
        assert head == '{"schema":"writfold-usage/1"}', head
        rows += rest
    return rows


def differ(mode, plain, looked):
    """Both sessions' request bodies, kept and compared, then the failure."""
    folder = own_home.folder()
    for name, bodies in (('plain', plain), ('looked', looked)):
        with open(f'{folder}/{name}.json', 'w') as out:
            for body in bodies:
                out.write(json.dumps(json.loads(body), indent=1) + '\n')
            out.write(f'{len(bodies)} requests\n')
    subprocess.call(['diff', '-u', f'{folder}/plain.json', f'{folder}/looked.json'])
    print('FAIL:', f'{mode}: the requests are the same with and without /usage; the diff is above')
    sys.exit(1)


os.environ.pop('WRITFOLD_SCREEN', None)


def main():
    for mode in ('full', 'inline'):
        plain = session(mode, False)
        looked = session(mode, True)
        if len(plain) != 3 or plain != looked:
            differ(mode, plain, looked)
        print('ok  ', f'{mode}: the requests are the same with and without /usage')

    rows = recorded()
    expect(len(rows) == 12 and all(json.loads(row)['via'] == 'key' for row in rows),
           'the record holds one line for each response')
    secrets = ('PTY-SENTINEL', 'sk-test', ROOT, 'BRANCH-SENTINEL', 's-full', 's-inline', RUN,
               'config.rs', 'how is the door')
    expect(not any(word in row for row in rows for word in secrets),
           'and no key, path, branch, session, run or prompt')

    count = len(REQUESTS)
    out = subprocess.check_output(
        ['sh', '-c', f'{ENV} "{AGENT}" --kb "{KB}" --run {RUN} --session s-inline '
         '--model openai --prompt /usage'], cwd=KB, text=True, stdin=subprocess.DEVNULL)
    expect('This session' in out and 'main' in out and '440' in out and len(REQUESTS) == count,
           '--prompt /usage prints the session\'s rows and sends nothing')
    expect('PTY-SENTINEL' not in out and 'sk-test' not in out, 'and no key')
    print('all ok')


if __name__ == '__main__':
    main()
