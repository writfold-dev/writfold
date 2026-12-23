"""`writfold-agent choose` on a pseudo-terminal (#1155).

    python3 choose_pty.py path/to/writfold-agent

The list is drawn on the terminal and the ticked ids go to standard output,
here a pipe. Exits 1 on the first failure.
"""
import fcntl
import os
import pty
import select
import signal
import struct
import subprocess
import sys
import termios
import time

import own_home

AGENT = own_home.binary(1)
ROWS = ['--title', 'Optional', '--lead', 'Add anything else?', '--note', 'None is needed.',
        '--row', 'plugin', 'Claude Code plugin', 'hooks and skills',
        '--row', 'crawl', 'The crawler', '--fetches pages',
        '--does', 'plugin', 'runs', '$ claude plugin install writfold@writfold',
        '--does', 'crawl', 'writes', '~/.local/bin/writfold-crawl']


def check(name, ok, shown=b''):
    print(('ok   ' if ok else 'FAIL ') + name)
    if not ok:
        print('    ' + repr(shown))
        sys.exit(1)


class Run:
    """`choose` with the pseudo-terminal as its controlling terminal, its
    standard input `/dev/null` and its standard output a pipe, as under a
    script's `$(...)`."""

    def __init__(self, args=ROWS, columns=100, rows=40, env=None):
        out_read, out_write = os.pipe()
        err_read, err_write = os.pipe()
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack('HHHH', rows, columns, 0, 0))
            null = os.open(os.devnull, os.O_RDONLY)
            os.dup2(null, 0)
            os.dup2(out_write, 1)
            os.dup2(err_write, 2)
            os.environ.update(env or {})
            # The mode before and after, read on the terminal itself.
            script = 'stty -g </dev/tty >&2; "$@"; code=$?; stty -g </dev/tty >&2; exit $code'
            os.execv('/bin/sh', ['sh', '-c', 'trap : INT; ' + script, 'sh', AGENT, 'choose', *args])
        os.close(out_write)
        os.close(err_write)
        self.out, self.err, self.screen = out_read, err_read, b''

    def read(self, wanted=None, seconds=10.0):
        """What the terminal was sent, until `wanted`, the end of the run or
        `seconds`."""
        end = time.time() + seconds
        while time.time() < end and (wanted is None or wanted not in self.screen):
            exited = os.waitid(os.P_PID, self.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT) is not None
            chunk = b''
            if select.select([self.fd], [], [], 0.05)[0]:
                try:
                    chunk = os.read(self.fd, 65536)
                except OSError:
                    # Nothing holds the terminal open: before `choose` opens
                    # `/dev/tty`, or after the run.
                    time.sleep(0.02)
            self.screen += chunk
            if exited and not chunk:
                break
        return self.screen

    def send(self, keys, pause=0.1):
        os.write(self.fd, keys)
        time.sleep(pause)

    def drawn(self):
        self.read(b'enter adds nothing')
        check('the list is drawn', b'enter adds nothing' in self.screen, self.screen)
        time.sleep(0.5)

    def running(self):
        return os.waitid(os.P_PID, self.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT) is None

    def end(self):
        self.read(seconds=20)
        if self.running():
            os.killpg(self.pid, signal.SIGKILL)
            check('the run ends', False, self.screen)
        status = os.waitpid(self.pid, 0)[1]
        out = os.read(self.out, 65536)
        said = os.read(self.err, 65536).decode().splitlines()
        os.close(self.out)
        os.close(self.err)
        os.close(self.fd)
        return os.waitstatus_to_exitcode(status), out, said


def answered(name, keys, code, out):
    run = Run()
    run.drawn()
    for key in keys:
        run.send(key)
    got_code, got_out, said = run.end()
    check(f'{name}: exit {code}', got_code == code, (got_code, run.screen, said))
    check(f'{name}: prints {out!r}', got_out == out, got_out)
    check(f'{name}: the terminal mode is as it was', said[0] == said[-1], said)
    return run


def left_nothing(run):
    """Every row painted is gone: the screen is cleared from the first one."""
    last = run.screen.rsplit(b'\x1b[J', 1)
    check('its rows are removed', len(last) == 2 and b'Optional' not in last[1]
          and b'anything' not in last[1], run.screen[-300:])
    check('the cursor is shown again', b'\x1b[?25h' in last[1], last)


left_nothing(answered('space then enter', [b' ', b'\r'], 0, b'plugin\n'))
answered('both, by digits, in row order', [b'2', b'1', b'\r'], 0, b'plugin\ncrawl\n')
answered('down and space', [b'\x1b[B', b' ', b'\r'], 0, b'crawl\n')
answered('ticked twice', [b' ', b' ', b'\r'], 0, b'')
left_nothing(answered('escape', [b'1', b'\x1b'], 0, b''))
answered('q', [b'1', b'q'], 0, b'')
left_nothing(answered('ctrl+c', [b'1', b'\x03'], 130, b''))

# Keys typed before the list is drawn, or as it appears, do not answer it.
run = Run()
os.write(run.fd, b' \r')
run.read(b'enter adds nothing')
os.write(run.fd, b'1\r')
time.sleep(0.8)
run.read(seconds=0.2)
check('typed ahead: the list still waits', run.running(), run.screen)
check('typed ahead: nothing is ticked', b'1 ticked' not in run.screen, run.screen)
run.send(b'\r')
code, out, said = run.end()
check('typed ahead: enter then prints nothing', (code, out) == (0, b''), (code, out))

for ending, code in [(signal.SIGTERM, 143), (signal.SIGHUP, 129), (signal.SIGINT, 130)]:
    run = Run()
    run.drawn()
    # The list is the child of the shell that reads the terminal's mode.
    child = int(subprocess.check_output(['pgrep', '-P', str(run.pid)]).split()[0])
    os.kill(child, ending)
    got, out, said = run.end()
    check(f'signal {ending.name}: exit {code}', (got, out) == (code, b''), (got, out, run.screen))
    check(f'signal {ending.name}: the terminal mode is as it was', said[0] == said[-1], said)

# A terminal that closes ends the list: its reader would otherwise spin on the
# end of file.
run = Run()
run.drawn()
child = int(subprocess.check_output(['pgrep', '-P', str(run.pid)]).split()[0])
os.close(run.fd)
for _ in range(100):
    if not os.path.exists(f'/proc/{child}/fd/3'):
        break
    time.sleep(0.05)
ended = not os.path.exists(f'/proc/{child}/fd/3')
if not ended:
    os.kill(child, signal.SIGKILL)
check('closed terminal: the list ends', ended)
try:
    os.killpg(run.pid, signal.SIGKILL)
except ProcessLookupError:
    pass
os.waitpid(run.pid, 0)
os.close(run.out)
os.close(run.err)

# A resize repaints at the new width.
run = Run()
run.drawn()
fcntl.ioctl(run.fd, termios.TIOCSWINSZ, struct.pack('HHHH', 40, 50, 0, 0))
os.killpg(os.getpgid(run.pid), signal.SIGWINCH)
time.sleep(0.5)
run.send(b'\r')
code, out, said = run.end()
check('resize: still answers', code == 0, (code, said))


def refused(name, **given):
    run = Run(**given)
    code, out, said = run.end()
    check(f'{name}: exit 2', (code, out) == (2, b''), (code, out, said))
    check(f'{name}: one line says why', len(said) == 3 and said[1].startswith('writfold-agent choose: '), said)
    check(f'{name}: nothing was drawn', run.screen == b'', run.screen)


refused('TERM=dumb', env={'TERM': 'dumb'})
refused('39 columns', columns=39)
refused('too few rows', rows=6)
refused('a --does for no row', args=ROWS + ['--does', 'path', 'adds', 'a line'])
refused('no row', args=['--title', 'T', '--lead', 'L'])
refused('a control character', args=['--title', 'T', '--lead', 'L', '--row', 'a', 'b\x1b[2J', 'c'])
run = Run(columns=40)
run.read(b'ticked')
time.sleep(0.5)
run.send(b'\r')
check('40 columns draws', run.end()[0] == 0)

# No terminal at all.
ran = subprocess.run([AGENT, 'choose', *ROWS], stdin=subprocess.DEVNULL, capture_output=True,
                     start_new_session=True, timeout=20)
check('no terminal: exit 2, one line, nothing printed',
      ran.returncode == 2 and ran.stdout == b'' and len(ran.stderr.splitlines()) == 1,
      (ran.returncode, ran.stdout, ran.stderr))
helped = subprocess.run([AGENT, '--help'], capture_output=True, timeout=20, check=True)
check('choose is not in --help', b'choose' not in helped.stdout, helped.stdout)
print('choose: ok')
