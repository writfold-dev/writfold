"""Every terminal script takes its binaries from here (#1032). Importing it
gives the script its own HOME and XDG folders, which everything it starts
inherits, so a test reads and writes nothing of the operator's.
`tests/isolation.rs` fails a script that takes a binary any other way.
"""

import atexit
import glob
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

FOLDERS = ('HOME', 'XDG_CONFIG_HOME', 'XDG_STATE_HOME', 'XDG_DATA_HOME', 'XDG_CACHE_HOME')


def folder(prefix=None):
    """A new empty folder that is removed when the script ends, also when it
    fails or is ended by `timeout`. A forked child leaves it alone."""
    made = tempfile.mkdtemp(prefix=prefix)
    atexit.register(_remove, made, os.getpid())
    return made


def _remove(made, owner):
    if os.getpid() != owner:
        return
    # A script that failed did not stop its terminal server, and nobody
    # could once the socket is gone.
    for sock in glob.glob(os.path.join(made, '*.sock')):
        try:
            subprocess.run(['tmux', '-S', sock, 'kill-server'], capture_output=True, timeout=5)
        except (OSError, subprocess.TimeoutExpired):
            pass
    # What the server ran may still be writing for a moment.
    for _ in range(50):
        shutil.rmtree(made, ignore_errors=True)
        if not os.path.exists(made):
            return
        time.sleep(0.1)


# Python skips `atexit` when a signal ends it; `sys.exit` does not. SIGINT
# already raises; nothing can be done about SIGKILL.
for ending in (signal.SIGTERM, signal.SIGHUP):
    signal.signal(ending, lambda number, _: sys.exit(128 + number))
ROOT = folder('writfold-own-')
for name in FOLDERS:
    os.environ[name] = os.path.join(ROOT, name)
    os.makedirs(os.environ[name])
# No script reaches a provider by oversight: one with a server names it.
os.environ['OPENAI_BASE_URL'] = 'http://127.0.0.1:9/v1'


# A debug build writes here each row the painter had to change because a
# source drew it raw (#1461): a script that saw one has failed.
NET_LOG = os.path.join(ROOT, 'net.log')
os.environ['WRITFOLD_NET_LOG'] = NET_LOG
# And here each frame that only the interface's longest sleep brought (#1793):
# its source did not wake the loop, or its deadline was not named.
LATE_LOG = os.path.join(ROOT, 'late.log')
os.environ['WRITFOLD_LATE_LOG'] = LATE_LOG
LOGS = ((NET_LOG, 'rows held what a terminal acts on, drawn raw'),
        (LATE_LOG, 'frames waited for the end of the longest sleep'))


def _logs(owner):
    if os.getpid() != owner:
        return
    failed = False
    for name, what in LOGS:
        if os.path.exists(name):
            with open(name, errors='replace') as log:
                rows = log.read().splitlines()
            print(f'FAIL: {len(rows)} {what}: {rows[:5]}', flush=True)
            failed = True
    if failed:
        _remove(ROOT, owner)
        os._exit(1)


atexit.register(_logs, os.getpid())


def binary(position):
    """The binary named by the script's argument at `position`."""
    return os.path.abspath(sys.argv[position])


KEYS_ROW = re.compile(r'^  (ESC×2 |ESC |esc |\[esc|alt\+enter |shift\+enter |ctrl\+[oc] |\^O |Stop )')


def keys_row(rows):
    """Where the last row of the status line stands: its keys are at the
    left, and no agent row starts with one."""
    found = [at for at, row in enumerate(rows) if KEYS_ROW.match(row)]
    return found[-1] if found else None


def status_line(text):
    """The three rows of the status line as they are now, each with its runs
    of blanks as one, joined: where, how, what is left, the keys, the news."""
    rows = text.splitlines()
    at = keys_row(rows)
    return '' if at is None else ' '.join(' '.join(row.split()) for row in rows[max(at - 2, 0):at + 1])


def idle(text):
    """No turn runs: the status line offers the rewind and no working line
    stands over the prompt. A turn that was never seen to run leaves no
    closing line in the transcript, so none is waited for."""
    return 'ESC×2 rewind' in status_line(text) and '… (' not in text


def kill_server(sock):
    """End the tmux server on `sock`, so that a new one may start there.
    `kill-server` returns before the old server has gone, and a `new-session`
    that reaches it fails with `server exited unexpectedly`: without the
    socket file the next client starts its own."""
    subprocess.run(['tmux', '-S', sock, 'kill-server'], capture_output=True, timeout=5)
    try:
        os.unlink(sock)
    except FileNotFoundError:
        pass


# The last row of a box that does not have the keyboard: until it is gone
# every key goes to the prompt.
WAITS = 'ctrl+g to answer'


def box_takes_keys(shown, seconds=15):
    """Wait until the box on the screen has taken the keyboard by itself: the
    prompt is empty, and no key came for a second. `shown` gives the screen."""
    time.sleep(0.2)
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        rows = shown()
        if WAITS not in (rows if isinstance(rows, str) else '\n'.join(rows)):
            return
        time.sleep(0.1)
    print('FAIL: the box never took the keyboard')
    print(shown())
    sys.exit(1)
