"""Read-only console controls. Pass --tmux to check real cells separately."""
import fcntl
import os
from pathlib import Path
import pty
import re
import select
import shutil
import struct
import subprocess
import sys
import tempfile
import termios
import time

AGENT = Path(sys.argv[1]).resolve()
RUN = 'run-20261101T090000Z-a1b2c3'
BASIC = Path(__file__).resolve().parents[3] / 'fixtures/kb/basic'


def drive(args, cols):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 28, cols, 0, 0))
    saved = termios.tcgetattr(slave)
    child = subprocess.Popen(args, stdin=slave, stdout=slave, stderr=slave)
    seen = bytearray()

    def until(target):
        chunk = bytearray()
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            if select.select([master], [], [], 0.1)[0]:
                data = os.read(master, 65536)
                seen.extend(data)
                chunk.extend(data)
                if target in chunk:
                    return
            elif child.poll() is not None:
                break
        raise RuntimeError((target, bytes(seen[-650:])))

    try:
        until(b'read-only')
        # A paste is one edit, never two submissions. Keep typing while Core reads.
        os.write(master, b'\033[200~/find harbor-api\r\n' + '界'.encode() + b'\033[201~')
        until('界'.encode())
        if b'PgUp' not in seen:
            until(b'PgUp')
        os.write(master, b'\x7f\x7f\r')
        until(b'harbor-api.json')
        os.write(master, b'\x03' if cols == 60 else b'/quit\r')
        until(b'\033[?1049l')
        assert child.wait(timeout=5) == 0
        assert termios.tcgetattr(slave) == saved
        assert b'\033[?2004h' in seen and b'\033[?2004l' in seen
        assert b'\033]52;' not in seen
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()
        os.close(master)
        os.close(slave)


def cells(args, root):
    def tmux(*command):
        return subprocess.check_output(['tmux', '-S', str(root / 'test.sock'), '-f', '/dev/null',
                                        *command], timeout=5).decode('utf8')

    def wait_for(text, rule=None):
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline:
            screen = tmux('capture-pane', '-p')
            lines = screen.splitlines()
            if text in screen and (rule is None or (len(lines) == 28 and lines[-5] == rule)):
                return lines
        raise RuntimeError((text, screen))

    tmux('new-session', '-d', '-x', '120', '-y', '28', *args)
    try:
        for cols in [120, 60, 120]:
            tmux('resize-window', '-x', str(cols), '-y', '28')
            wait_for('● Core exit 0', '─' * cols)
            tmux('send-keys', '-l', 'hello界')
            wait_for('❯ hello界')
            rows = wait_for('● Core exit 0')
            assert rows[0].startswith('● Core exit 0') and RUN in rows[1], rows
            assert rows[-2] == '╭─ read-only · ' + RUN and '/packet' in rows[-1], rows
            assert re.fullmatch('─{%d}' % cols, rows[-5]), rows
            tmux('send-keys', 'Home', 'Delete', 'End', 'BSpace', 'Left', 'X')
            wait_for('❯ ellXo')
            tmux('send-keys', 'Escape')
            wait_for('❯\n')
    finally:
        tmux('kill-server')


def check(root):
    os.chdir(root)
    os.environ.update(HOME=str(root), GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL=os.devnull,
                      LC_ALL='C.UTF-8', WRITFOLD_KB=str(root / 'decoy'))
    kb = root / 'kb'
    shutil.copytree(BASIC, kb)
    args = [AGENT, '--kb', kb, '--run', RUN]

    def plain(*opts, status=0):
        result = subprocess.run([AGENT, *opts], capture_output=True, timeout=12)
        assert result.returncode == status, (opts, result)
        return result.stdout + result.stderr

    assert b'--run' in plain('--kb', kb, '--once', status=2)
    assert b'--kb' in plain('--run', RUN, '--once', status=2)
    assert b'--once' in plain(*args[1:], status=1)
    assert b'packet=partial' in plain(*args[1:], '--once', status=2)
    with (kb / 'runs' / RUN / 'checkpoint.md').open('a') as file:
        file.write('Do not print the escape: \033]52;c;RmFrZQ==\007\n')
    for command in [('init', '-q', '-b', 'main'), ('add', '.'),
                    ('-c', 'user.name=Fixture', '-c', 'user.email=test@example.invalid', 'commit', '-qm', 'start')]:
        subprocess.run(['git', *command], cwd=kb, check=True, timeout=5)
    packet = plain(*args[1:], '--once')
    assert b'packet=complete' in packet and b'measure flush time' in packet, packet
    assert b'\033' not in packet and b'\007' not in packet and b'RmFrZQ' in packet
    missing = plain('--kb', kb, '--run', 'missing', '--once', status=2)
    assert b'no-record' in missing and b'flush time' not in missing
    for width in (60, 120):
        drive(args, width)
    if '--tmux' in sys.argv:
        cells(args, root)
    subprocess.run(['git', 'diff', '--exit-code', 'HEAD'], cwd=kb, check=True, timeout=5)


with tempfile.TemporaryDirectory() as scratch:
    check(Path(scratch))
