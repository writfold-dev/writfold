"""A gate call that a kill cut, answered at a terminal (#1542).

    python3 cut_pty.py path/to/writfold-agent

A session runs a gate and is killed after the call's intent: its journal
ends there, Core's ledger holds the attempt open, and the receipt is gone.
The session is then resumed at a terminal, where the model reads a file and
edits it.

- In `auto` the edit is refused and the box offers the operator's answers.
  "abandon the attempt" is told to the journal at once (its `abandoned`
  line is there while the session still runs), the call leaves the count
  of uncertain calls, and the next edit runs.
- In `open` nothing is refused and no box is drawn: one quiet line says
  what happened to the call, once, and both edits run. The same
  session is afterwards not continued with nobody at the terminal.

The gate runs contained, so a host with no sandbox runs nothing here
(`--no-commands`). Everything is in a temporary folder, the home folder too
(`own_home`). Exits 1 on the first failure.
"""
import fcntl
import glob
import http.server
import json
import os
import pty
import re
import select
import struct
import subprocess
import sys
import termios
import threading
import time

import own_home

AGENT = own_home.binary(1)
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
CALL = open(os.path.join(FIXTURES, 'call.sse')).read()
TEXT = open(os.path.join(FIXTURES, 'text.sse')).read()
# What the model asks next, in order; then it answers in words.
QUEUE = []
GATE = ('schema = "writfold-gate/1"\nid = "quick"\nversion = 1\nclass = "mechanical"\n'
        'argv = ["true"]\ntimeout_seconds = 30\nscope = ["inventory/**"]\noutputs = []\n')
ABANDONED = '{"abandoned":{"call":1}}'


def asks(tool, args):
    """The recorded call, asking `tool` with `args`."""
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
    return ''.join(rows)


def change(before, after):
    return [asks('read', {'path': 'notes.txt'}),
            asks('edit', {'path': 'notes.txt', 'before': before, 'after': after})]


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        self.rfile.read(int(self.headers.get('Content-Length', '0')))
        stream = QUEUE.pop(0) if QUEUE else TEXT
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Connection', 'close')
        self.end_headers()
        try:
            self.wfile.write(stream.encode())
            self.wfile.flush()
        except OSError:
            pass
        self.close_connection = True

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.daemon_threads = True
threading.Thread(target=server.serve_forever, daemon=True).start()
os.environ.update(OPENAI_API_KEY='sk-test-PTY-SENTINEL-0123456789', TERM='xterm-256color',
                  OPENAI_BASE_URL=f'http://127.0.0.1:{server.server_address[1]}')


def check(name, ok, shown=''):
    print(('ok   ' if ok else 'FAIL ') + name)
    if not ok:
        print(shown)
        sys.exit(1)


class Session:
    def __init__(self, kb, more):
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack('HHHH', 50, 200, 0, 0))
            os.chdir(kb)
            os.execv(AGENT, [AGENT, '--kb', kb, '--session', 's-cut', '--model', 'openai', *more])
        self.seen = b''

    def until(self, what, seconds=30):
        end = time.time() + seconds
        while time.time() < end and not what():
            if select.select([self.fd], [], [], 0.05)[0]:
                try:
                    chunk = os.read(self.fd, 65536)
                except OSError:
                    time.sleep(0.02)
                    continue
                self.seen += chunk
                if b'\x1b[6n' in chunk:
                    os.write(self.fd, b'\x1b[1;1R')
        return what()

    def text(self):
        """What was drawn, with no sequences and one space between words."""
        plain = re.sub(rb'\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*\x07|\x1b[=>]', b' ', self.seen)
        return ' '.join(plain.decode('utf-8', 'replace').split())

    def shows(self, words, seconds=30):
        return self.until(lambda: words in self.text(), seconds)

    def says(self, line):
        os.write(self.fd, line.encode())
        self.until(lambda: False, 0.3)
        os.write(self.fd, b'\r')

    def end(self):
        os.close(self.fd)
        end = time.time() + 10
        while time.time() < end:
            if os.waitpid(self.pid, os.WNOHANG)[0]:
                return True
            time.sleep(0.05)
        return False


def cut_world():
    """A KB whose session `s-cut` ran the gate and was killed after the
    call's intent; the attempt is open and its receipt is gone."""
    kb = own_home.folder()
    os.makedirs(os.path.join(kb, 'inventory', 'assets'))
    os.makedirs(os.path.join(kb, '.writfold', 'gates'))
    for path, text in (('.writfold/gates/quick.toml', GATE), ('inventory/assets/.gitkeep', ''),
                       ('notes.txt', 'one\n')):
        with open(os.path.join(kb, path), 'w') as out:
            out.write(text)
    git = ['git', '-C', kb, '-c', 'user.name=t', '-c', 'user.email=t@example.invalid']
    subprocess.run([*git, 'init', '-q'], check=True)
    subprocess.run([*git, 'add', '-A'], check=True)
    subprocess.run([*git, 'commit', '-q', '-m', 'fixture'], check=True)
    script = os.path.join(own_home.folder(), 'script.json')
    with open(script, 'w') as out:
        json.dump({'prompt': 'Run the gate.', 'turns': [
            [{'call': {'tool': 'kb', 'kind': 'kb', 'subject': 'gate run quick'}}], ['done']]}, out)
    ran = subprocess.run([AGENT, '--kb', kb, '--session', 's-cut', '--script', script],
                         cwd=kb, capture_output=True, text=True)
    check('the gate ran in the first sitting', ran.returncode == 0, ran.stdout + ran.stderr)
    [journal] = glob.glob(os.path.join(kb, '.git', 'writfold', 'journal', '*s-cut.jsonl'))
    rows = open(journal).read().splitlines()
    intent = next(at for at, row in enumerate(rows) if '"intent"' in row)
    with open(journal, 'w') as out:
        out.write('\n'.join(rows[:intent + 1]) + '\n')
    [ledger] = glob.glob(os.path.join(kb, '.git', 'writfold', 'attempts', '*.jsonl'))
    lines = [row for row in open(ledger).read().splitlines() if row.strip()]
    begun = [json.loads(row) for row in lines if '"closed"' not in row]
    check('the ledger holds the one attempt', len(begun) == 1 and 'receipt' in begun[0], lines)
    with open(ledger, 'w') as out:
        out.write('\n'.join(row for row in lines if '"closed"' not in row) + '\n')
    os.remove(os.path.join(kb, begun[0]['receipt']))
    return kb, journal


def notes(kb):
    return open(os.path.join(kb, 'notes.txt')).read()


def answered():
    kb, journal = cut_world()
    QUEUE[:] = change('one', 'two')
    session = Session(kb, [])
    check('auto: the session opens', session.shows('AUTO'), session.text()[-600:])
    session.until(lambda: False, 1)
    session.says('go')
    check('auto: the edit is refused and the box offers the answers',
          session.shows('abandon the attempt'), session.text()[-1500:])
    check('auto: the refusal names the call', 'of gate quick, call 1 (run ' in session.text(),
          session.text()[-1500:])
    check('auto: nothing was changed', notes(kb) == 'one\n', notes(kb))
    check('auto: the journal says nothing of it yet', ABANDONED not in open(journal).read())
    check('auto: the call is counted as uncertain', '1 uncertain call' in session.text(), session.text()[-600:])
    # The first answer on offer is the one chosen when the box opens: no
    # receipt was found, so reconciling is not on offer.
    check('auto: the box takes the answer', session.shows('enter sends this answer'), session.text()[-1500:])
    session.until(lambda: False, 1)
    os.write(session.fd, b'\r')
    check('auto: the answer is carried out', session.shows('recorded as failed and closed'),
          session.text()[-1500:])
    # At once: the session still runs, and no resume came between.
    check('auto: the journal holds the line at once',
          session.until(lambda: open(journal).read().count(ABANDONED) == 1, 5),
          open(journal).read()[-600:])
    # The view is told at once too. The call's block was drawn before and
    # is the shell's now; the count of uncertain calls is drawn again.
    session.until(lambda: False, 1.5)
    after = session.text().rsplit('recorded as failed and closed', 1)[-1]
    check('auto: the call is no longer counted as uncertain',
          'S-TAB mode' in after and 'uncertain call' not in after, after[-800:])
    session.until(lambda: False, 1)
    if notes(kb) != 'two\n':
        QUEUE[:] = change('one', 'two')
        session.says('go on')
    check('auto: the next edit runs', session.until(lambda: notes(kb) == 'two\n', 30),
          session.text()[-1500:])
    check('auto: the session leaves', session.end())
    check('auto: the line is there once', open(journal).read().count(ABANDONED) == 1)


def settled():
    """`/settle` raises the box nobody was refused into (#1555)."""
    kb, journal = cut_world()
    session = Session(kb, [])
    check('settle: the session opens', session.shows('AUTO'), session.text()[-600:])
    session.until(lambda: False, 1)
    session.says('/status')
    check('settle: /status says what holds and the one word',
          session.shows('/settle answers them') and 'holds' in session.text(), session.text()[-1500:])
    session.until(lambda: False, 1)
    session.says('/settle')
    check('settle: the attempt has its box', session.shows('abandon the attempt'), session.text()[-1500:])
    check('settle: the box takes the answer', session.shows('enter sends this answer'), session.text()[-1500:])
    session.until(lambda: False, 1)
    os.write(session.fd, b'\r')
    check('settle: the answer is carried out', session.shows('recorded as failed and closed'),
          session.text()[-1500:])
    session.until(lambda: False, 1.5)
    session.says('/settle')
    check('settle: then there is nothing', session.shows('nothing holds the session, and no call'),
          session.text()[-1500:])
    check('settle: the session leaves', session.end())


def cleared():
    """An uncertain call that no attempt holds: cleared once, and for good."""
    kb = own_home.folder()
    with open(os.path.join(kb, 'notes.txt'), 'w') as out:
        out.write('one\n')
    os.makedirs(os.path.join(kb, 'inventory', 'assets'))
    git = ['git', '-C', kb, '-c', 'user.name=t', '-c', 'user.email=t@example.invalid']
    subprocess.run([*git, 'init', '-q'], check=True)
    script = os.path.join(own_home.folder(), 'script.json')
    with open(script, 'w') as out:
        json.dump({'prompt': 'Edit.', 'turns': [
            [{'call': {'tool': 'edit', 'kind': 'write', 'subject': 'notes.txt',
                       'args': json.dumps({'before': 'one', 'after': 'two'})}}], ['done']]}, out)
    ran = subprocess.run([AGENT, '--kb', kb, '--session', 's-cut', '--script', script],
                         cwd=kb, capture_output=True, text=True)
    check('the edit ran in the first sitting', ran.returncode == 0, ran.stdout + ran.stderr)
    [journal] = glob.glob(os.path.join(kb, '.git', 'writfold', 'journal', '*s-cut.jsonl'))
    rows = open(journal).read().splitlines()
    intent = next(at for at, row in enumerate(rows) if '"intent"' in row)
    with open(journal, 'w') as out:
        out.write('\n'.join(rows[:intent + 1]) + '\n')
    session = Session(kb, [])
    check('clear: the call is uncertain', session.shows('1 uncertain call'), session.text()[-900:])
    session.until(lambda: False, 1)
    session.says('/settle')
    check('clear: the box names the call and what clearing means',
          session.shows('uncertain call #') and session.shows('nothing is run'), session.text()[-1500:])
    check('clear: the box takes the answer', session.shows('enter sends this answer'), session.text()[-1500:])
    session.until(lambda: False, 1)
    os.write(session.fd, b'\r')
    check('clear: the answer is carried out', session.shows('cleared; nothing was run'),
          session.text()[-1500:])
    check('clear: the journal says who and which call',
          session.until(lambda: '"cleared":{' in open(journal).read(), 5)
          and '"by":"operator"' in open(journal).read(), open(journal).read()[-600:])
    check('clear: the session leaves', session.end())
    again = Session(kb, [])
    check('clear: a resume opens', again.shows('AUTO'), again.text()[-600:])
    again.until(lambda: False, 1.5)
    check('clear: and does not count it again', 'uncertain' not in again.text().rsplit('S-TAB', 1)[-1],
          again.text()[-900:])
    again.says('/settle')
    check('clear: nothing is left', again.shows('no call is uncertain'), again.text()[-900:])
    check('clear: the second session leaves', again.end())


def in_open():
    kb, journal = cut_world()
    QUEUE[:] = change('one', 'two')
    session = Session(kb, ['--open'])
    check('open: the session opens', session.shows('OPEN'), session.text()[-600:])
    session.until(lambda: False, 1)
    session.says('go')
    check('open: the edit runs', session.until(lambda: notes(kb) == 'two\n', 30), session.text()[-1500:])
    check('open: one quiet line says what happened',
          session.shows('call 1 (gate quick) was cut off and nobody knows how it ended; open went on; /settle answers it'),
          session.text()[-1500:])
    session.until(lambda: False, 1)
    QUEUE[:] = change('two', 'three')
    session.says('go on')
    check('open: the second edit runs', session.until(lambda: notes(kb) == 'three\n', 30),
          session.text()[-1500:])
    session.until(lambda: False, 1)
    # The screen is drawn again from its start now and then: what is
    # counted is the last drawing, and the verdicts the journal holds.
    text = session.text()
    # A drawing may start below the session's first block: the note of the
    # mode is the row above what is counted.
    last = text.rsplit('the operator switched to open', 1)[-1]
    check('open: it was said once, not at every edit',
          last.count('open went on') == 1 and '+ three' in last, last[-2500:])
    judged = [row for row in open(journal).read().splitlines()
              if '"site":"pre-tool"' in row and '"decision":"pass"' not in row]
    check('open: every call passed', not judged, judged)
    check('open: no box and no refusal',
          'abandon the attempt' not in text and 'not run: attempts' not in text, text[-2500:])
    check('open: the session leaves', session.end())
    check('open: nothing was learned, so the journal says nothing', ABANDONED not in open(journal).read())
    # The session was in open, so at a terminal: no sitting without an
    # operator continues it, and the policy is never left untold of a mode.
    script = os.path.join(own_home.folder(), 'alone.json')
    with open(script, 'w') as out:
        json.dump({'prompt': 'go', 'turns': [[{'call': {
            'tool': 'edit', 'kind': 'write', 'subject': 'notes.txt',
            'args': json.dumps({'before': 'three', 'after': 'four'})}}], ['done']]}, out)
    alone = subprocess.run([AGENT, '--kb', kb, '--session', 's-cut', '--script', script],
                           cwd=kb, capture_output=True, text=True)
    said = alone.stdout + alone.stderr
    check('alone after open: no sitting without an operator continues it',
          alone.returncode != 0 and 'was opened at a terminal' in said and notes(kb) == 'three\n',
          said[-1500:])


if '--no-commands' in sys.argv:
    print('skip: no gate runs without a sandbox')
else:
    answered()
    settled()
    cleared()
    in_open()
print('cut: ok')
