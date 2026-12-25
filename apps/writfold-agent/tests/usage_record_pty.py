"""The record of use (#883) turned off, or unwritable, changes no request; off,
it also adds no line. The sessions are `usage_pty.py`'s, with `/usage` opened
and used all along.

    python3 usage_record_pty.py path/to/writfold-agent path/to/writfold

Exits 1 on the first failure.
"""
import os
import sys

import own_home

sys.dont_write_bytecode = True
import usage_pty as usage

usage.AGENT = own_home.binary(1)

plain = usage.session('full', False)
rows = usage.recorded()
usage.expect(len(plain) == 3 and len(rows) == 3, 'with the record on, a line for each response')

# The operator's file turns it off: nothing is added and nothing else differs.
usage.put(usage.MINE, 'schema = "writfold-harness/1"\n[usage]\nrecord = false\n')
off = usage.session('full', True)
usage.expect(off == plain and usage.recorded() == rows,
             'with the record off the requests are the same and no line is added')
os.remove(usage.MINE)
# A record that cannot be written stops nothing.
usage.put(f'{usage.ROOT}/plain', 'a file where a folder should be')
broken = usage.session('full', True, state=f'{usage.ROOT}/plain')
usage.expect(broken == plain, 'an unwritable record changes no request')

print('all ok')
