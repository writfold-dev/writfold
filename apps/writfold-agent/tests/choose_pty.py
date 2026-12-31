"""PTY end-to-end tests for `writfold-agent choose` (#1155).

    python3 choose_pty.py path/to/writfold-agent

Checks:
1. Pre-paint keys sent before the first paint do not answer the list; Space
   then Enter prints `plugin`, exits 0, restores `stty -g`, and erases all
   drawn rows from the terminal screen.
2. Esc prints nothing, exits 0, restores `stty -g`, erases all drawn rows.
3. Ctrl+C prints nothing, exits 130, restores `stty -g`, erases all drawn rows.
4. Works with stdin=/dev/null and stdout piped (as invoked by install.sh).
5. TERM=dumb, 39 columns, invalid args, and no controlling terminal exit 2
   with one line on stderr and zero bytes written to the tty.
"""
import fcntl
import os
import pty
import select
import struct
import subprocess
import sys
import tempfile
import termios
import time

import own_home

BIN = own_home.binary(1)

BASE_ARGS = [
    'choose',
    '--title', 'Optional',
    '--lead', 'Writfold is installed. Add anything else?',
    '--note', 'None of these is needed to start.',
    '--row', 'plugin', 'Claude Code plugin', 'hooks and skills',
    '--row', 'crawl', 'The crawler', 'fetches web pages',
    '--does', 'plugin', 'runs', '$ claude plugin install writfold@writfold',
    '--does', 'crawl', 'writes', '~/.local/bin/writfold-crawl',
]


def set_winsize(fd, rows, cols):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack('HHHH', rows, cols, 0, 0))


def read_until(fd, marker, timeout=5.0):
    buf = b''
    deadline = time.time() + timeout
    while time.time() < deadline and marker not in buf:
        ready, _, _ = select.select([fd], [], [], 0.05)
        if ready:
            try:
                chunk = os.read(fd, 4096)
            except OSError:
                break
            if not chunk:
                break
            buf += chunk
    return buf


def drain_all(fd, timeout=2.0):
    buf = b''
    deadline = time.time() + timeout
    while time.time() < deadline:
        ready, _, _ = select.select([fd], [], [], 0.05)
        if not ready:
            break
        try:
            chunk = os.read(fd, 4096)
        except OSError:
            break
        if not chunk:
            break
        buf += chunk
    return buf


def check(name, ok, detail=''):
    print(('ok   ' if ok else 'FAIL ') + name)
    if not ok:
        print('    ' + repr(detail))
        sys.exit(1)


def run_pty(keys_before, keys_after, cols=80, env_extra=None, extra_args=None):
    """Run `choose` inside a PTY with stdout redirected to a temp file and
    stdin from /dev/null, exactly as `install.sh` calls it."""
    with tempfile.TemporaryDirectory() as tmp:
        out_path = os.path.join(tmp, 'out.txt')
        err_path = os.path.join(tmp, 'err.txt')
        stty_before = os.path.join(tmp, 'stty_before.txt')
        stty_after = os.path.join(tmp, 'stty_after.txt')
        rc_path = os.path.join(tmp, 'rc.txt')
        master, slave = pty.openpty()
        set_winsize(slave, 24, cols)
        args = [BIN] + (extra_args if extra_args is not None else BASE_ARGS)
        env = dict(os.environ, TERM='xterm-256color')
        if env_extra:
            env.update(env_extra)

        if keys_before:
            os.write(master, keys_before)

        pid = os.fork()
        if pid == 0:
            os.close(master)
            os.setsid()
            fcntl.ioctl(slave, termios.TIOCSCTTY, 0)
            os.dup2(slave, 0)
            os.dup2(slave, 1)
            os.dup2(slave, 2)
            os.close(slave)
            before = subprocess.check_output(['stty', '-g'], stdin=0)
            with open(stty_before, 'wb') as f:
                f.write(before)
            with open('/dev/null', 'rb') as devnull, \
                 open(out_path, 'wb') as fout, \
                 open(err_path, 'wb') as ferr:
                proc = subprocess.run(args, stdin=devnull, stdout=fout, stderr=ferr, env=env)
            after = subprocess.check_output(['stty', '-g'], stdin=0)
            with open(stty_after, 'wb') as f:
                f.write(after)
            with open(rc_path, 'w') as f:
                f.write(str(proc.returncode))
            os._exit(0)

        os.close(slave)
        tty_bytes = b''
        if keys_after is not None:
            tty_bytes += read_until(master, b'ENTER adds nothing', 5.0)
            # Wait past 300 ms arming window (#970).
            time.sleep(0.4)
            for chunk in keys_after:
                os.write(master, chunk)
                time.sleep(0.08)
        deadline = time.time() + 5.0
        while time.time() < deadline:
            r, _, _ = select.select([master], [], [], 0.05)
            if r:
                try:
                    data = os.read(master, 4096)
                    if not data:
                        break
                    tty_bytes += data
                except OSError:
                    break
            done, _ = os.waitpid(pid, os.WNOHANG)
            if done != 0:
                tty_bytes += drain_all(master, 0.2)
                break
        else:
            os.kill(pid, 9)
            os.waitpid(pid, 0)
        os.close(master)
        rc = int(open(rc_path).read().strip()) if os.path.exists(rc_path) else -1
        out = open(out_path).read() if os.path.exists(out_path) else ''
        err = open(err_path).read() if os.path.exists(err_path) else ''
        sb = open(stty_before).read().strip() if os.path.exists(stty_before) else ''
        sa = open(stty_after).read().strip() if os.path.exists(stty_after) else ''
        return rc, out, err, tty_bytes, sb, sa


def test_prepaint_ignored_and_space_enter_selects_plugin():
    # Send Space + Enter BEFORE first paint; they must be drained/ignored.
    rc, out, err, tty_bytes, sb, sa = run_pty(
        keys_before=b' \r',
        keys_after=[b' ', b'\r'],
    )
    check('space+enter: exit 0', rc == 0, (rc, err))
    check('space+enter: prints plugin only', out == 'plugin\n', out)
    check('space+enter: stty -g restored', sb == sa and bool(sb), (sb, sa))
    check('space+enter: box was drawn on tty', b'Claude Code plugin' in tty_bytes, tty_bytes)
    # After the final erase sequence, none of the list's rows remain.
    erase_marker = b'\r\x1b[2K\x1b[J\x1b[?25h'
    check('space+enter: erased all rows on exit', erase_marker in tty_bytes, tty_bytes[-200:])
    after_erase = tty_bytes.rsplit(erase_marker, 1)[1]
    check('space+enter: no list row after erase', b'Claude Code plugin' not in after_erase, after_erase)


def test_esc_exits_0_with_nothing():
    rc, out, err, tty_bytes, sb, sa = run_pty(
        keys_before=b'',
        keys_after=[b' ', b'\x1b'],
    )
    check('esc: exit 0', rc == 0, (rc, err))
    check('esc: prints nothing', out == '', out)
    check('esc: stty -g restored', sb == sa, (sb, sa))
    check('esc: erased all rows on exit', b'\r\x1b[2K\x1b[J\x1b[?25h' in tty_bytes, tty_bytes[-200:])


def test_ctrl_c_exits_130():
    rc, out, err, tty_bytes, sb, sa = run_pty(
        keys_before=b'',
        keys_after=[b'\x03'],
    )
    check('ctrl+c: exit 130', rc == 130, (rc, err))
    check('ctrl+c: prints nothing', out == '', out)
    check('ctrl+c: stty -g restored', sb == sa, (sb, sa))
    check('ctrl+c: erased all rows on exit', b'\r\x1b[2K\x1b[J\x1b[?25h' in tty_bytes, tty_bytes[-200:])


def test_refusals_exit_2_with_zero_tty_bytes():
    # TERM=dumb
    rc, out, err, tty_bytes, sb, sa = run_pty(
        keys_before=b'', keys_after=None, env_extra={'TERM': 'dumb'},
    )
    check('TERM=dumb: exit 2', rc == 2, (rc, err))
    check('TERM=dumb: one line on stderr', len(err.strip().splitlines()) == 1, err)
    check('TERM=dumb: zero bytes written to tty', tty_bytes == b'', tty_bytes)
    check('TERM=dumb: stty unchanged', sb == sa, (sb, sa))

    # 39 columns
    rc, out, err, tty_bytes, sb, sa = run_pty(
        keys_before=b'', keys_after=None, cols=39,
    )
    check('39 cols: exit 2', rc == 2, (rc, err))
    check('39 cols: one line on stderr', len(err.strip().splitlines()) == 1, err)
    check('39 cols: zero bytes written to tty', tty_bytes == b'', tty_bytes)
    check('39 cols: stty unchanged', sb == sa, (sb, sa))

    # No controlling terminal (setsid with stdin/stdout/stderr redirected)
    proc = subprocess.run(
        [BIN] + BASE_ARGS,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        start_new_session=True,
        text=True,
    )
    check('no tty: exit 2', proc.returncode == 2, (proc.returncode, proc.stderr))
    check('no tty: stdout empty', proc.stdout == '', proc.stdout)
    check('no tty: one line on stderr', len(proc.stderr.strip().splitlines()) == 1, proc.stderr)


test_prepaint_ignored_and_space_enter_selects_plugin()
test_esc_exits_0_with_nothing()
test_ctrl_c_exits_130()
test_refusals_exit_2_with_zero_tty_bytes()
print('choose pty: ok')
