"""The agent picker through a real terminal (#530), through tmux.

    python3 picker.py path/to/writfold-agent

Runs `writfold-agent --load-live` (16 agents) in a pane and checks: the
prompt is addressed, `Down` enters the list, `x` asks and any key but `y`
keeps, `m` opens a mail line for the focused agent and Esc drops it, `Enter` opens an agent with the chrome at the bottom, `Esc` leaves
and the inline screen is the one it was, a press focuses, a second opens,
a press on `main` returns. Exits 1 on the first failure.
"""
import os
import subprocess
import sys
import tempfile
import time

import own_home

# These look at the shell's scrollback; the full screen is full_pty.py's.
os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = own_home.binary(1)
ROOT = tempfile.mkdtemp()
SOCK = os.path.join(ROOT, 'p.sock')


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p').splitlines()


def keys(*names):
    for name in names:
        tmux('send-keys', name)
        time.sleep(0.8)


def click(row):
    tmux('send-keys', '-l', f'\x1b[<0;5;{row}M\x1b[<0;5;{row}m')
    time.sleep(1.5)


def rows(word):
    return [number + 1 for number, text in enumerate(screen()) if word in text]


def expect(ok, what):
    if not ok:
        print('FAIL:', what)
        print('\n'.join(screen()))
        tmux('kill-server')
        sys.exit(1)
    print('ok  ', what)


tmux('new-session', '-d', '-x', '100', '-y', '30', AGENT, '--load-live', '90')
time.sleep(8)
inline = screen()
expect(any('❯ To agent-0 │' in line for line in inline), 'the prompt is addressed')
keys('Down', 'Down')
expect(any('❯   ○ agent-2' in line for line in screen()), 'Down twice focuses the second child')
keys('x')
expect(any('stop agent-2?' in line and 'y stop' in line for line in screen()), 'x asks')
keys('n')
expect(any('stop agent-2?' not in line for line in screen()), 'any other key keeps it')
expect(any('❯   ○ agent-2' in line for line in screen()), 'the focus is unchanged')
keys('m')
expect(any('❯ To agent-2 ✉ │' in line for line in screen()), 'm opens a one-line mail prompt for the focused agent')
expect(any('mail to agent-2' in line and 'enter send' in line for line in screen()), 'the status line names the mail keys')
keys('x', 'Escape')
expect(any('❯   ○ agent-2' in line for line in screen()), 'Esc drops the line and the list is as it was')
expect(any('❯ To agent-0' not in line or '✉' not in line for line in screen()), 'the mail prompt is gone')
keys('Enter')
opened = screen()
expect('agent-0 › agent-2' in opened[0], 'the breadcrumb names the agent')
expect(any('❯ To agent-0 │' in line for line in opened), 'the chrome is at the bottom')
keys('Escape')
after = screen()
expect('agent-0 › agent-2' not in after[0], 'Esc leaves the opened view')
def chrome(lines):
    return [l for l in lines if l.strip() and 'token' not in l and 'rows' not in l]


expect(chrome(after)[-9:] == chrome(inline)[-9:], 'leaving restores the inline rows')
row = rows('agent-2')[-1]
click(row)
expect(any('❯   ○ agent-2' in line for line in screen()), 'a press focuses')
click(row)
expect('agent-0 › agent-2' in screen()[0], 'a press on the focused row opens')
click(30 - 5 + 1)
expect('agent-0 › agent-2' not in screen()[0], 'a press on main returns')
tmux('kill-server')
print('picker: all checks passed')
