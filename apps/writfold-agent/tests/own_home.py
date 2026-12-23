"""Every terminal script takes its binaries from here (#1032). Importing it
gives the script its own HOME and XDG folders, which everything it starts
inherits, so a test reads and writes nothing of the operator's.
`tests/isolation.rs` fails a script that takes a binary any other way.
"""

import atexit
import os
import shutil
import sys
import tempfile

FOLDERS = ('HOME', 'XDG_CONFIG_HOME', 'XDG_STATE_HOME', 'XDG_DATA_HOME', 'XDG_CACHE_HOME')

ROOT = tempfile.mkdtemp(prefix='writfold-own-')
atexit.register(shutil.rmtree, ROOT, ignore_errors=True)
for name in FOLDERS:
    os.environ[name] = os.path.join(ROOT, name)
    os.makedirs(os.environ[name])


def binary(position):
    """The binary named by the script's argument at `position`."""
    return os.path.abspath(sys.argv[position])
