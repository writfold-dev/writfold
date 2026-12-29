"""A session whose terminal goes away, or that a signal ends, leaves
(#1178, #1545).

    python3 hangup_pty.py path/to/writfold-agent [--no-commands]

The pseudo-terminal's other side is closed, with `SIGHUP` as usual and
ignored (as under `nohup`), at an idle prompt, while a command runs and while
a reply streams; and `SIGHUP`, `SIGTERM` and `SIGINT` alone, also while a
gate runs. Each time the process ends within seconds, its command is stopped
and the journal ends with `session-end`; after a signal the terminal is given
back, the process dies of the signal, and the gate's attempt is closed in
Core's ledger. A session that cannot end in order (a read that never returns)
leaves at its limit, with the terminal given back. A sitting with no terminal
sitting whose output is the terminal that closes ends in order as well.
Exits 1 on the first failure. `--no-commands` leaves out the scenes that need
a command to run, for a host with no sandbox.
"""
import fcntl
import glob
import http.server
import json
import os
import pty
import select
import signal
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
ROOT = own_home.folder()
CALL = open(os.path.join(FIXTURES, 'call.sse')).read()
TEXT = open(os.path.join(FIXTURES, 'text.sse')).read()
SCENE = {}


def runs(command):
    """The recorded call, asking to run `command`."""
    rows = []
    for event in CALL.split('\n\n'):
        head, _, data = event.partition('data: ')
        if not data or 'function_call_arguments.delta' in event:
            continue
        data = json.loads(data)
        args = json.dumps({'command': command})
        if 'arguments' in data:
            data['arguments'] = args
        if data.get('item', {}).get('type') == 'function_call':
            data['item']['name'] = 'run'
            if data['item']['arguments']:
                data['item']['arguments'] = args
        rows.append(f'{head}data: {json.dumps(data)}\n\n')
    return ''.join(rows)


def asks(tool, args):
    """The recorded call, asking `tool` with `args`."""
    return runs('x').replace('"name": "run"', f'"name": "{tool}"').replace(
        json.dumps(json.dumps({'command': 'x'})), json.dumps(json.dumps(args)))


def gate():
    """The recorded call, asking the `kb` tool to run the gate `slow`."""
    return asks('kb', {'line': 'gate run slow'})


GATE = ('schema = "writfold-gate/1"\nid = "slow"\nversion = 1\nclass = "mechanical"\n'
        'argv = ["sleep", "{}"]\ntimeout_seconds = 600\nscope = ["inventory/**"]\noutputs = []\n')


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get('Content-Length', '0'))).decode()
        SCENE['asked'] = True
        stream = TEXT
        if SCENE['kind'] == 'command' and 'function_call_output' not in body:
            stream = runs(f'sleep {SCENE["sleep"]}; echo done')
        if SCENE['kind'] == 'gate' and 'function_call_output' not in body:
            stream = gate()
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Connection', 'close')
        self.end_headers()
        try:
            for block in stream.split('\n\n'):
                self.wfile.write((block + '\n\n').encode())
                self.wfile.flush()
                if SCENE['kind'] == 'stream' and 'output_text.delta' in block:
                    time.sleep(30)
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
        print('    ' + repr(shown)[-1500:])
        sys.exit(1)


def cpu(pid):
    with open(f'/proc/{pid}/stat') as stat:
        fields = stat.read().rsplit(')', 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf('SC_CLK_TCK')


def told(path, most=2000):
    try:
        with open(path, 'rb') as held:
            return held.read()[-most:].decode(errors='replace').strip()
    except OSError as error:
        return type(error).__name__


def doing(pid):
    """What a process that should have ended is doing."""
    rows = [row for row in told(f'/proc/{pid}/status', 4000).splitlines() if row.startswith('Sig')]
    for task in sorted(glob.glob(f'/proc/{pid}/task/*')):
        state = told(f'{task}/stat').rsplit(')', 1)[-1].split()[:1]
        rows.append(f'thread {os.path.basename(task)} {told(task + "/comm")} {state} {told(task + "/wchan")}')
        stack = told(f'{task}/stack')
        if stack != 'PermissionError':
            rows.append(stack)
    for held in glob.glob(f'/proc/{pid}/fd/*'):
        try:
            rows.append(f'fd {os.path.basename(held)} {os.readlink(held)}')
        except OSError:
            pass
    return '\n'.join(rows)


def sleepers():
    found = subprocess.run(['pgrep', '-f', f'sleep {SCENE["sleep"]}'], capture_output=True, text=True)
    return [int(pid) for pid in found.stdout.split()]


class Session:
    def __init__(self, kb, ignored, script=None):
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack('HHHH', 40, 110, 0, 0))
            # What ignores a signal is inherited, and a session leaves
            # an ignored one so: a shell's `&` ignores the interrupt.
            signal.signal(signal.SIGINT, signal.SIG_DFL)
            signal.signal(signal.SIGTERM, signal.SIG_DFL)
            signal.signal(signal.SIGHUP, signal.SIG_IGN if ignored else signal.SIG_DFL)
            os.chdir(kb)
            how = ['--script', script] if script else ['--model', 'openai']
            os.execv(AGENT, [AGENT, '--kb', kb, '--session', 's-gone', *how])
        self.seen = b''

    def until(self, what, seconds=30):
        end = time.time() + seconds
        while time.time() < end and not what():
            if select.select([self.fd], [], [], 0.05)[0]:
                try:
                    chunk = os.read(self.fd, 65536)
                except OSError:
                    # The process gave the terminal up.
                    time.sleep(0.02)
                    continue
                self.seen += chunk
                if b'\x1b[6n' in chunk:
                    os.write(self.fd, b'\x1b[1;1R')
        return what()

    def ended(self):
        return os.waitid(os.P_PID, self.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT) is not None


def gone(name, kind, ignored=False, hangup=None):
    if kind in ('command', 'gate', 'plain') and '--no-commands' in sys.argv:
        print(f'skip {name}: no command runs without a sandbox')
        return
    kb = own_home.folder()
    os.makedirs(os.path.join(kb, 'inventory', 'assets'))
    subprocess.run(['git', '-C', kb, 'init', '-q'], check=True)
    SCENE.clear()
    SCENE.update(kind=kind, asked=False, sleep=f'311.{os.getpid()}{len(name)}')
    plain = kind in ('plain', 'stuck')
    if kind == 'plain':
        # No terminal sitting: the script's one prompt, its lines written
        # to the terminal as to any output.
        kind = 'gate'
    if kind == 'gate':
        os.makedirs(os.path.join(kb, '.writfold', 'gates'))
        with open(os.path.join(kb, '.writfold', 'gates', 'slow.toml'), 'w') as out:
            out.write(GATE.format(SCENE['sleep']))
        with open(os.path.join(kb, 'inventory', 'assets', '.gitkeep'), 'w'):
            pass
        git = ['git', '-C', kb, '-c', 'user.name=t', '-c', 'user.email=t@example.invalid']
        subprocess.run([*git, 'add', '-A'], check=True)
        subprocess.run([*git, 'commit', '-q', '-m', 'gate'], check=True)
    script = os.path.join(own_home.folder(), 'script.json') if plain else None
    if plain:
        # A request nobody answers never returns, and no stop reaches it:
        # that session cannot end in order.
        turns = ([[{'call': {'tool': 'kb', 'kind': 'kb', 'subject': 'find held'}}], 'hold']
                 if kind == 'stuck' else
                 [[{'call': {'tool': 'kb', 'kind': 'kb', 'subject': 'gate run slow'}}], ['done']])
        with open(script, 'w') as out:
            json.dump({'prompt': 'go', 'turns': turns}, out)
    session = Session(kb, ignored, script)
    if not plain:
        check(f'{name}: the session opens', session.until(lambda: b'AUTO' in session.seen), session.seen)
    pattern = os.path.join(kb, '.git', 'writfold', 'journal', '*s-gone.jsonl')

    def up():
        # Leaving does not wait for a start that is still under way.
        return any('"site":"session-start"' in open(path).read() for path in glob.glob(pattern))

    check(f'{name}: the session has started', session.until(up), session.seen)
    session.until(lambda: False, 1)
    if kind != 'idle':
        if not plain:
            os.write(session.fd, b'go')
            session.until(lambda: False, 0.3)
            os.write(session.fd, b'\r')

        def asked_held():
            return any('"subject":"find held"' in open(path).read() for path in glob.glob(pattern))

        busy = {'command': sleepers, 'gate': sleepers, 'stuck': asked_held}.get(kind, lambda: SCENE['asked'])
        check(f'{name}: the turn is under way', session.until(busy), session.seen)
        session.until(lambda: False, 1)
    used = cpu(session.pid)
    if hangup:
        os.kill(session.pid, hangup)
        session.until(session.ended, 8)
    else:
        os.close(session.fd)
    end = time.time() + 8
    spent = 0.0
    while time.time() < end and not session.ended():
        spent = cpu(session.pid) - used
        time.sleep(0.05)
    ended = session.ended()
    if not ended:
        print(doing(session.pid))
        for path in glob.glob(pattern):
            print('the journal ends:', told(path))
        os.kill(session.pid, signal.SIGKILL)
    code = os.waitstatus_to_exitcode(os.waitpid(session.pid, 0)[1])
    check(f'{name}: the process ends', ended, f'{spent:.1f} s of CPU')
    if hangup:
        check(f'{name}: the process dies of the signal', code == -hangup, code)
    if plain and kind != 'stuck':
        # Not a panic (101), and not an error of writing: the hangup.
        check(f'{name}: the process dies of the hangup', code == -signal.SIGHUP, code)
    time.sleep(0.5)
    left = sleepers()
    for pid in left:
        os.kill(pid, signal.SIGKILL)
    check(f'{name}: no command is left', not left, left)
    [journal] = glob.glob(pattern)
    with open(journal, 'rb') as lines:
        data = lines.read()
    rows = [json.loads(row) for row in data.splitlines()]
    last = json.dumps(rows[-1])
    if kind == 'stuck':
        check(f'{name}: it left at its limit, not in order', 'session-end' not in last, last)
    else:
        check(f'{name}: the journal is whole and ends the session',
              data.endswith(b'\n') and 'session-end' in last, last)
    if kind == 'gate':
        ledgers = glob.glob(os.path.join(kb, '.git', 'writfold', 'attempts', '*.jsonl'))
        lines = [json.loads(row) for path in ledgers for row in open(path).read().splitlines() if row]
        begun = [row['attempt'] for row in lines if 'attempt' in row]
        closed = [row['closed'] for row in lines if 'closed' in row]
        check(f'{name}: the gate\'s attempt is closed', len(begun) == 1 and closed == begun, lines)
    if hangup and not plain:
        check(f'{name}: the terminal is given back', b'\x1b[?2004l' in session.seen, session.seen[-300:])
        os.close(session.fd)
    elif hangup:
        os.close(session.fd)


def unread(name, how):
    """A terminal that stops reading holds up whoever writes to it, and
    the end at the limit comes all the same (#1545)."""
    kb = own_home.folder()
    os.makedirs(os.path.join(kb, 'inventory', 'assets'))
    subprocess.run(['git', '-C', kb, 'init', '-q'], check=True)
    SCENE.clear()
    SCENE.update(kind='idle', asked=False, sleep=f'311.{os.getpid()}0')
    session = Session(kb, False)
    check(f'{name}: the session opens', session.until(lambda: b'AUTO' in session.seen), session.seen)
    session.until(lambda: False, 1)
    os.set_blocking(session.fd, False)

    def full():
        return any(
            told(f'{task}/wchan') in ('wait_woken', 'n_tty_write')
            for task in glob.glob(f'/proc/{session.pid}/task/*')
        )

    # Typed and drawn, and nothing of it read.
    end = time.time() + 60
    held = 0
    while time.time() < end and held < 50 and not session.ended():
        try:
            os.write(session.fd, b'a ')
        except OSError:
            pass
        time.sleep(0.01)
        held = held + 1 if full() else 0
    check(f'{name}: the session waits for its terminal', held >= 50, doing(session.pid))
    os.kill(session.pid, how)
    end = time.time() + 15
    while time.time() < end and not session.ended():
        time.sleep(0.05)
    ended = session.ended()
    if not ended:
        print(doing(session.pid))
        os.kill(session.pid, signal.SIGKILL)
    code = os.waitstatus_to_exitcode(os.waitpid(session.pid, 0)[1])
    check(f'{name}: the process ends', ended)
    check(f'{name}: the process dies of the signal', code == -how, code)
    lines = termios.tcgetattr(session.fd)[3]
    check(f'{name}: the terminal is out of raw mode', lines & termios.ICANON, oct(lines))
    os.close(session.fd)


unread('a terminal nobody reads, SIGTERM', signal.SIGTERM)
gone('idle, closed', 'idle')
gone('idle, closed, no SIGHUP', 'idle', ignored=True)
gone('command, closed', 'command')
gone('command, closed, no SIGHUP', 'command', ignored=True)
gone('stream, closed, no SIGHUP', 'stream', ignored=True)
gone('command, SIGHUP alone', 'command', hangup=signal.SIGHUP)
gone('idle, SIGTERM', 'idle', hangup=signal.SIGTERM)
gone('command, SIGTERM', 'command', hangup=signal.SIGTERM)
gone('command, SIGINT', 'command', hangup=signal.SIGINT)
gone('stream, SIGTERM', 'stream', hangup=signal.SIGTERM)
gone('gate, SIGTERM', 'gate', hangup=signal.SIGTERM)
gone('a request that never returns, SIGTERM', 'stuck', hangup=signal.SIGTERM)
gone('no terminal sitting, closed', 'plain')
print('hangup: ok')
