"""The terminal is restored after a panic (#453).

    python3 panic_restore.py path/to/examples/panic_restore

Runs the probe (the real terminal.rs, see examples/panic_restore.rs) on a
pseudo-terminal. Once it says `ready`, the tty must be in raw mode; after a
worker thread panics, the bytes the probe wrote must hold the restore, and
the tty must be cooked again while the process is still alive, so only the
panic hook can have done it. `leave` is the normal exit, for comparison.
Exits 1 on the first failure.
"""
import os
import pty
import select
import subprocess
import sys
import tempfile
import termios
import time
import tty

import own_home

PROBE = own_home.binary(1)
ENTER = [b'\x1b[?2004h', b'\x1b[?25l', b'\x1b[?1000h\x1b[?1006h', b'\x1b[?1049h']
# What a restore writes: overlay left, mouse and paste off, cursor shown.
RESTORE = [b'\x1b[?1049l', b'\x1b[?1000l\x1b[?1006l', b'\x1b[?2004l', b'\x1b[?25h']
KITTY_PROBE = b'\x1b[?u\x1b[c'
KITTY_ON = b'\x1b[>1u'
KITTY_OFF = b'\x1b[<u'


def cooked(fd):
    return bool(termios.tcgetattr(fd)[3] & termios.ICANON)


def cooked_by(fd, seconds=5):
    """Whether the terminal is cooked within `seconds`. A restore writes its
    bytes first and changes the terminal's mode after them, so one look when
    the last byte arrives can be too early on a busy machine (#1144)."""
    deadline = time.time() + seconds
    while not cooked(fd):
        if time.time() >= deadline:
            return False
        time.sleep(0.01)
    return True


def read_until(fd, wanted, seconds):
    got = b''
    end = time.time() + seconds
    while time.time() < end and wanted not in got:
        ready, _, _ = select.select([fd], [], [], 0.1)
        if ready:
            try:
                chunk = os.read(fd, 4096)
            except OSError:
                break
            if not chunk:
                break
            got += chunk
    return got


def ended_by(pid, deadline):
    """Whether `pid` ended by `deadline`. A process's files close before it
    can be waited for, so one look after the terminal closes can be too
    early on a busy machine (#1144)."""
    while True:
        if os.waitpid(pid, os.WNOHANG) != (0, 0):
            return True
        if time.time() >= deadline:
            return False
        time.sleep(0.01)


def check(name, ok, shown=b''):
    print(('ok   ' if ok else 'FAIL ') + name)
    if not ok:
        print('    ' + repr(shown))
        sys.exit(1)


def the_wait():
    """The check of raw mode, against a restore that writes and only later
    changes the mode, and against one that never does."""
    for late, name in ((True, 'a late restore is waited for'),
                       (False, 'a restore that never comes is caught')):
        pid, fd = pty.fork()
        if pid == 0:
            before = termios.tcgetattr(0)
            tty.setraw(0)
            os.write(1, b'written')
            time.sleep(0.3)
            if late:
                termios.tcsetattr(0, termios.TCSANOW, before)
            os._exit(0)
        got = read_until(fd, b'written', 10)
        check(f'the wait: {name}', cooked_by(fd, 2) == late, got)
        os.waitpid(pid, 0)


def run(mode, raw=True):
    pid, fd = pty.fork()
    if pid == 0:
        os.execv(PROBE, [PROBE, mode])
    first = read_until(fd, b'ready', 10)
    check(f'{mode}: the probe took the terminal', all(seq in first for seq in ENTER), first)
    if raw:
        check(f'{mode}: raw mode is on', not cooked(fd), first)
    return pid, fd, first


def worker():
    pid, fd, first = run('worker')
    after = read_until(fd, RESTORE[-1], 5)
    time.sleep(0.2)
    after += read_until(fd, b'never', 0.5)
    check('worker: the process is still alive, so Drop did not run',
          os.waitpid(pid, os.WNOHANG) == (0, 0), after)
    check('worker: overlay, mouse, paste and cursor are given back',
          all(seq in after for seq in RESTORE), after)
    check('worker: the overlay is left before the cursor is shown',
          after.index(RESTORE[0]) < after.index(RESTORE[-1]), after)
    check('worker: raw mode is off', cooked_by(fd), after)
    os.kill(pid, 9)
    os.waitpid(pid, 0)


def leave():
    pid, fd, first = run('leave', raw=False)
    after = first.split(b'ready', 1)[1] + read_until(fd, RESTORE[-1], 5)
    check('leave: the terminal is given back', all(seq in after for seq in RESTORE), after)
    check('leave: raw mode is off', cooked_by(fd), after)
    os.waitpid(pid, 0)


def back():
    """`give_back` restores from a thread that cannot have standard output."""
    # Not asked whether raw mode is on: the probe gives the terminal back
    # as soon as it has said it is ready.
    # The first read may hold the restore already, on a busy machine.
    pid, fd, first = run('back', raw=False)
    after = first.split(b'ready', 1)[1]
    if RESTORE[-1] not in after:
        after += read_until(fd, RESTORE[-1], 5)
    check('back: the terminal is given back past the lock of standard output',
          all(seq in after for seq in RESTORE), after)
    check('back: raw mode is off', cooked_by(fd), after)
    check('back: the process is still alive, so nothing else restored it',
          os.waitpid(pid, os.WNOHANG) == (0, 0), after)
    os.kill(pid, 9)
    os.waitpid(pid, 0)


def faulted(mode):
    """A panic whose draft cannot be kept still ends the process promptly."""
    with tempfile.TemporaryDirectory() as kb:
        os.makedirs(os.path.join(kb, 'inventory', 'assets'))
        subprocess.run(['git', '-C', kb, 'init', '-q'], check=True)
        pid, fd = pty.fork()
        if pid == 0:
            os.execv(PROBE, [PROBE, mode, kb])
        began = time.time()
        after = read_until(fd, b'never', 8)
        check(f'{mode}: the process ended', ended_by(pid, began + 9), after)
        check(f'{mode}: and promptly', time.time() - began < 9.1, after)
        check(f'{mode}: the terminal is given back',
              all(seq in after for seq in RESTORE), after)
        check(f'{mode}: restored before the draft was begun',
              b'drafted' not in after or after.index(RESTORE[-1]) < after.index(b'drafted'),
              after)
        if mode == 'held':
            check('held: the draft gave up on the lock, not on time',
                  b'drafted' in after and b' false' in after.split(b'drafted', 1)[1], after)
        reports = os.path.join(kb, '.git', 'writfold', 'reports')
        check(f'{mode}: nothing was drafted', not os.path.exists(reports)
              or not os.listdir(reports), after)


def kitty():
    """When the terminal answers the kitty probe, KITTY_ON is written and every
    exit path restores KITTY_OFF; when only DA1 answers, neither is written (#1803)."""
    for mode in ('leave', 'worker', 'back'):
        pid, fd = pty.fork()
        if pid == 0:
            os.execv(PROBE, [PROBE, mode])
        seen = read_until(fd, KITTY_PROBE, 5)
        check(f'kitty {mode}: probe was sent', KITTY_PROBE in seen, seen)
        os.write(fd, b'\x1b[?0u\x1b[?62;c')
        first = seen + read_until(fd, b'ready', 5)
        check(f'kitty {mode}: enabled after answer', KITTY_ON in first, first)
        after = first.split(b'ready', 1)[1]
        if RESTORE[-1] not in after:
            after += read_until(fd, RESTORE[-1], 5)
        check(f'kitty {mode}: KITTY_OFF written on restore', KITTY_OFF in after, after)
        check(f'kitty {mode}: raw mode is off', cooked_by(fd), after)
        if mode != 'leave':
            os.kill(pid, 9)
        os.waitpid(pid, 0)

    pid, fd = pty.fork()
    if pid == 0:
        os.execv(PROBE, [PROBE, 'leave'])
    seen = read_until(fd, KITTY_PROBE, 5)
    check('kitty absent: probe was sent', KITTY_PROBE in seen, seen)
    os.write(fd, b'\x1b[?62;c')
    first = seen + read_until(fd, b'ready', 5)
    after = first.split(b'ready', 1)[1] + read_until(fd, RESTORE[-1], 5)
    whole = first + after
    check('kitty absent: KITTY_ON not sent', KITTY_ON not in whole, whole)
    check('kitty absent: KITTY_OFF not sent', KITTY_OFF not in whole, whole)
    os.waitpid(pid, 0)


def choose():
    """`choose` restores cooked mode, erases its rows and shows cursor on panic (#1155)."""
    pid, fd = pty.fork()
    if pid == 0:
        os.execv(PROBE, [PROBE, 'choose'])
    first = read_until(fd, b'ready', 10)
    check('choose: probe hid cursor and drew rows', b'\x1b[?25l' in first and b'ready' in first, first)
    check('choose: raw mode is on', not cooked(fd), first)
    after = read_until(fd, b'\x1b[?25h', 5)
    time.sleep(0.2)
    check('choose: process is still alive so Drop did not run',
          os.waitpid(pid, os.WNOHANG) == (0, 0), after)
    check('choose: erased drawn rows and showed cursor',
          b'\x1b[2A\r\x1b[2K\x1b[J\x1b[?25h' in after, after)
    check('choose: raw mode is off', cooked_by(fd), after)
    os.kill(pid, 9)
    os.waitpid(pid, 0)


the_wait()
worker()
leave()
back()
choose()
kitty()
for mode in ('held', 'stuck', 'twice'):
    faulted(mode)
print('panic restore: ok')
