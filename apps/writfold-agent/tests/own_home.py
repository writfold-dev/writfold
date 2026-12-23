"""Every terminal script takes its binaries from here (#1032). Importing it
gives the script its own HOME and XDG folders, which everything it starts
inherits, so a test reads and writes nothing of the operator's.
`tests/isolation.rs` fails a script that takes a binary any other way.
"""

import atexit
import glob
import os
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


def binary(position):
    """The binary named by the script's argument at `position`."""
    return os.path.abspath(sys.argv[position])
