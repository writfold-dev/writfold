"""What the terminal interface costs, from outside (#1806).

    python3 screen_budget_pty.py path/to/writfold-agent path/to/writfold

A session on a pseudo-terminal of 120 by 50, full screen and inline, against
a provider on this machine that notes when it sends each word. Counted:

- how often any thread of the program wakes while the session is at rest,
  and what it writes then;
- how often the thread that reads the keys wakes while a question stands,
  and how many frames are drawn then;
- how often the session thread wakes while the provider holds a request;
- the bytes and the frames of an answer of 600 words, 5 ms apart, and how
  soon a key pressed during one is shown.

A count over its budget in `screen_budget.json` fails. What a busy machine
changes is printed and fails only far from its budget, for load must not fail
a release: a time (a word to its bytes, Enter to the turn's first frame) at
twice the budget, a rate (frames a second) at half. Exits 1 on a failure.
"""
import fcntl
import http.server
import json
import os
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import termios
import threading
import time

import own_home

AGENT, WRITFOLD = own_home.binary(1), own_home.binary(2)
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
BUDGET = json.load(open(os.path.join(HERE, 'screen_budget.json')))['terminal']
TEXT = open(os.path.join(FIXTURES, 'text.sse')).read()
CALL = open(os.path.join(FIXTURES, 'call.sse')).read()
ROOT = own_home.folder()
KB = f'{ROOT}/kb'
WORDS, GAP = 600, 0.005
REST, STANDS = 20, 5
FRAME = b'\x1b[?2026h'
ANSI = re.compile(rb'\x1b(\[[0-9;?]*[a-zA-Z]|\][^\x07]*\x07)')
SENT = {}
ANSWERS = []
HELD, RELEASE = threading.Event(), threading.Event()


def delta(word):
    data = {'type': 'response.output_text.delta', 'item_id': 'msg_1',
            'output_index': 0, 'content_index': 0, 'delta': word}
    return f'event: response.output_text.delta\ndata: {json.dumps(data)}\n\n'.encode()


def edit():
    """The recorded call, asking for an edit: in confirm mode it asks."""
    args = json.dumps({'path': 'a.txt', 'before': 'one', 'after': 'two'})
    rows = []
    for event in CALL.split('\n\n'):
        head, _, data = event.partition('data: ')
        if not data or 'function_call_arguments.delta' in event:
            continue
        data = json.loads(data)
        if 'arguments' in data:
            data['arguments'] = args
        if data.get('item', {}).get('type') == 'function_call':
            data['item']['name'] = 'edit'
            if data['item']['arguments']:
                data['item']['arguments'] = args
        rows.append(f'{head}data: {json.dumps(data)}\n\n')
    return ''.join(rows).encode()


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        self.rfile.read(int(self.headers.get('Content-Length', '0')))
        answer = ANSWERS.pop(0) if ANSWERS else 'text'
        if answer == 'words':
            HELD.set()
            if not RELEASE.wait(30):
                return
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.end_headers()
        if answer == 'edit':
            self.wfile.write(edit())
            return
        if answer != 'words':
            self.wfile.write(TEXT.encode())
            return
        head, rest = TEXT.split('event: response.output_text.delta', 1)
        tail = 'event: response.output_text.done' + rest.split('event: response.output_text.done')[1]
        self.wfile.write(head.encode())
        # The frame that shows the turn is seen before the first word.
        time.sleep(1)
        words = [f'w{n:03} ' for n in range(WORDS)]
        due = time.monotonic()
        for word in words:
            due += GAP
            time.sleep(max(0, due - time.monotonic()))
            SENT[word.strip()] = time.monotonic()
            self.wfile.write(delta(word))
            self.wfile.flush()
        self.wfile.write(tail.replace('Café is open.', ''.join(words)).encode())

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()


def run(*cmd):
    return subprocess.check_output(cmd, cwd=KB, text=True, stderr=subprocess.STDOUT)


os.makedirs(f'{KB}/inventory/assets')
open(f'{KB}/inventory/assets/.gitkeep', 'w').close()
with open(f'{KB}/a.txt', 'w') as made:
    made.write('one\n')
run('git', 'init', '-q')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
RUN = next(word for word in run(WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo',
                                '--task', 'review', '--note', 'start').split() if word.startswith('run-'))


class Session:
    """The program on a terminal of its own, and every byte it wrote with
    the time it was read."""

    def __init__(self, screen, name, mode):
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.chdir(KB)
            os.environ.update(WRITFOLD_SCREEN=screen, OPENAI_API_KEY='k', TERM='xterm-256color',
                              OPENAI_BASE_URL=f'http://127.0.0.1:{server.server_address[1]}')
            time.sleep(0.2)
            os.execv(AGENT, [AGENT, '--kb', KB, '--run', RUN, '--session', name, '--model', 'openai',
                             '--mode', mode])
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack('HHHH', 50, 120, 0, 0))
        self.read = []
        self.until(lambda: 'for commands' in self.text(), 'the prompt')
        self.quiet()

    def take(self, seconds):
        """Read what comes within `seconds`: whether anything did."""
        if not select.select([self.fd], [], [], max(0, seconds))[0]:
            return False
        got = os.read(self.fd, 65536)
        self.read.append((time.monotonic(), got))
        # A terminal answers where its cursor is.
        for _ in range(got.count(b'\x1b[6n')):
            os.write(self.fd, b'\x1b[1;1R')
        return True

    def text(self, since=0):
        return ANSI.sub(b'', b''.join(got for _, got in self.read[since:])).decode(errors='replace')

    def until(self, ok, what, seconds=30):
        end = time.monotonic() + seconds
        while not ok():
            if time.monotonic() > end:
                self.end()
                sys.exit(f'FAIL: never: {what}\n{self.text()[-3000:]}')
            self.take(0.2)

    def quiet(self, seconds=2):
        """Until nothing was written for `seconds`."""
        while self.take(seconds):
            pass

    def wakes(self, seconds, only=None):
        """How often a second a thread of the program ran again after it had
        waited, by the kernel's count, and what was written meanwhile. A
        thread that was only made to give way did not wake."""
        def count():
            total = {}
            for task in os.listdir(f'/proc/{self.pid}/task'):
                with open(f'/proc/{self.pid}/task/{task}/status') as status:
                    rows = dict(row.split(':', 1) for row in status.read().splitlines())
                if only in (None, rows['Name'].strip()):
                    total[task] = int(rows['voluntary_ctxt_switches'])
            return total
        before, begun, at = count(), time.monotonic(), len(self.read)
        while time.monotonic() < begun + seconds:
            self.take(begun + seconds - time.monotonic())
        after = count()
        if only and (len(before) != 1 or before.keys() != after.keys()):
            sys.exit(f'FAIL: expected one continuing thread named {only}: {before}, {after}')
        if not after:
            sys.exit(f'FAIL: no thread is named {only}')
        woke = sum(n - before.get(task, 0) for task, n in after.items())
        return woke / seconds, b''.join(got for _, got in self.read[at:])

    def end(self):
        os.kill(self.pid, signal.SIGKILL)
        os.waitpid(self.pid, 0)
        os.close(self.fd)


def middle(values, part):
    values = sorted(values)
    return values[min(len(values) - 1, int(len(values) * part))]


def streamed(session, rows):
    """An answer of many words: what it wrote, and when each word came."""
    HELD.clear()
    RELEASE.clear()
    ANSWERS.append('words')
    SENT.clear()
    os.write(session.fd, b'go on')
    session.quiet(0.5)
    at, pressed = len(session.read), time.monotonic()
    os.write(session.fd, b'\r')
    session.until(lambda: '… (' in session.text(at), 'the turn runs')
    rows['ms from Enter to the turn'] = (session.read[-1][0] - pressed) * 1000
    # No deadline, input or answer. Count the engine's thread alone, not
    # the HTTP transport or the thread drawing the turn (#1829).
    session.until(HELD.is_set, 'the provider has the request')
    session.wakes(0.5)
    rate, _ = session.wakes(2, 'session')
    rows['session wakes in two seconds awaiting a provider'] = rate * 2
    RELEASE.set()
    session.until(lambda: len(SENT) == WORDS, 'every word is sent')
    done = time.monotonic()
    session.until(lambda: f'w{WORDS - 1:03}' in session.text(at), 'the last word is shown')
    # Each word against the first read whose text holds it.
    stream = [(when, got) for when, got in session.read[at:] if when >= SENT['w000']]
    shown, tail = {}, ''
    for when, got in stream:
        text = tail + ANSI.sub(b'', got).decode(errors='replace')
        for word in re.findall(r'w\d{3}', text):
            shown.setdefault(word, when)
        tail = text[-3:]
    waits = [(shown[word] - sent) * 1000 for word, sent in SENT.items() if word in shown]
    rows['words never shown'] = WORDS - len(waits)
    rows['bytes a word'] = sum(len(got) for _, got in stream) / WORDS
    rows['ms from a word to its bytes, p50'] = middle(waits, 0.5)
    rows['ms from a word to its bytes, p99'] = middle(waits, 0.99)
    rows['frames a second'] = sum(got.count(FRAME) for _, got in stream) / (done - SENT['w000'])


def typed(session, rows):
    """Keys pressed while an answer streams: none waits for its next frame."""
    ANSWERS.append('words')
    SENT.clear()
    os.write(session.fd, b'again\r')
    session.until(lambda: len(SENT) > 20, 'the second answer streams')
    waits = []
    for n in range(20):
        # Against the frames of the stream at another moment each time.
        session.wakes(0.05 + n * 0.0017)
        at, pressed = len(session.read), time.monotonic()
        os.write(session.fd, b'z')
        session.until(lambda: 'z' in session.text(at), 'the letter')
        waits.append((session.read[-1][0] - pressed) * 1000)
    if len(SENT) == WORDS:
        sys.exit('FAIL: the answer ended before the keys')
    rows['ms from a key to its frame in a stream, p95'] = middle(waits, 0.95)


def measured(screen):
    rows = {}
    session = Session(screen, f's-{screen}', 'auto')
    rows['wakes a second at rest'], wrote = session.wakes(REST)
    rows['bytes at rest'] = len(wrote)
    streamed(session, rows)
    session.quiet()
    typed(session, rows)
    session.end()
    session = Session(screen, f'q-{screen}', 'confirm')
    ANSWERS.append('edit')
    os.write(session.fd, b'x')
    session.quiet(0.5)
    os.write(session.fd, b'\r')
    session.until(lambda: 'run this call, once' in session.text(), 'the question')
    # Its first second is over, and the frame that gives it the keyboard came.
    session.wakes(2)
    rows['wakes a second of the reader, a question standing'], wrote = session.wakes(STANDS, 'keys')
    rows['frames a second, a question standing'] = wrote.count(FRAME) / STANDS
    session.end()
    return rows


failed = False
for screen in ('full', 'inline'):
    for name, value in measured(screen).items():
        budget = BUDGET[f'{screen} {name}']
        kind, most = budget['kind'], budget['budget']
        ok = {'count': value <= most, 'time': value <= 2 * most, 'rate': value >= most / 2}[kind]
        failed |= not ok
        print(f'{"ok  " if ok else "FAIL"} {screen:6} {name}: {value:.1f}, {kind} budget {most}')
sys.exit(1 if failed else 0)
