"""Rows that the terminal moves (#1807), in tmux.

    python3 moved_rows_tmux.py path/to/writfold-agent path/to/writfold

The unit test paints random sessions two ways: with rows moved, and with
every changed row written whole. This plays what both wrote in tmux panes of
the same size, up to a few frames of each session. The pane with rows moved
has to show the same, colours included, and have the same rows above it.
The unit tests are looked for in `deps` beside writfold-agent, where
`cargo test -p writfold-agent --bins --no-run` leaves them.
Exits 1 on the first difference.
"""
import glob
import os
import shlex
import subprocess
import sys
import time

import own_home

ROOT = own_home.folder()
SOCK, STREAMS = f'{ROOT}/s.sock', f'{ROOT}/streams'
TEST = 'moved::screens_tests::a_terminal_shows_the_same_whether_rows_are_moved_or_written'
END = b'\x1b[?2026l'
SESSIONS = 40


def tmux(*args):
    return subprocess.run(['tmux', '-S', SOCK, '-f', '/dev/null', *args], check=True, capture_output=True, text=True).stdout


def shows(path, size):
    """What a pane of this size shows, and keeps, once it got the bytes."""
    columns, rows = size.split('x')
    pane = os.path.basename(path).replace('.', '_')
    # Raw, so that the bytes come as they are; the title says it has them all.
    play = f"stty raw -echo; cat {shlex.quote(path)}; printf '\\033]2;all\\007'; sleep 600"
    tmux('new-session', '-d', '-s', pane, '-x', columns, '-y', rows, play)
    limit = time.time() + 20
    while tmux('display', '-p', '-t', pane, '#{pane_title}').strip() != 'all':
        if time.time() > limit:
            sys.exit(f'FAIL {pane} did not take its bytes')
        time.sleep(0.02)
    what = tmux('capture-pane', '-p', '-e', '-S', '-', '-t', pane)
    kept = tmux('display', '-p', '-t', pane, '#{history_size} #{?cursor_flag,#{cursor_x} #{cursor_y},hidden}')
    tmux('kill-session', '-t', pane)
    return what, kept


def unit_tests():
    """The newest build of them, which names the test within."""
    beside = os.path.join(os.path.dirname(own_home.binary(1)), 'deps', 'writfold_agent-*')
    for path in sorted(glob.glob(beside), key=os.path.getmtime, reverse=True):
        if os.access(path, os.X_OK) and TEST.split('::')[-1].encode() in open(path, 'rb').read():
            return path
    sys.exit('FAIL no unit tests are built: cargo test -p writfold-agent --bins --no-run')


os.mkdir(STREAMS)
subprocess.run([unit_tests(), TEST], check=True, env={**os.environ, 'WRITFOLD_MOVED_STREAMS': STREAMS}, stdout=subprocess.DEVNULL)
tmux('new-session', '-d', '-s', 'keep', 'sleep 3600')
tmux('set', '-g', 'status', 'off')
tmux('set', '-g', 'history-limit', '5000')
looked = 0
try:
    for mode in ('inline', 'full'):
        for moved in sorted(glob.glob(f'{STREAMS}/{mode}-*.moved'))[:SESSIONS]:
            size = moved.split('.')[-2]
            pair = [open(path, 'rb').read().split(END) for path in (moved, moved[:-5] + 'whole')]
            frames = len(pair[0]) - 1
            if frames != len(pair[1]) - 1 or frames < 50:
                sys.exit(f'FAIL {moved}: {frames} and {len(pair[1]) - 1} frames')
            for upto in (frames // 4, frames // 2, frames):
                seen = []
                for way, parts in zip(('moved', 'whole'), pair):
                    path = f'{ROOT}/{os.path.basename(moved)[:-6]}.{upto}.{way}'
                    with open(path, 'wb') as out:
                        out.write(b''.join(part + END for part in parts[:upto]))
                    seen.append(shows(path, size))
                if seen[0] != seen[1]:
                    print(*(f'{what}\n{kept}' for what, kept in seen), sep='\n--- whole:\n')
                    sys.exit(f'FAIL {os.path.basename(moved)} after {upto} frames')
                looked += 1
finally:
    tmux('kill-server')
if looked < 100:
    sys.exit(f'FAIL only {looked} screens were compared')
print(f'ok   {looked} screens are the same with rows moved and with rows written')
