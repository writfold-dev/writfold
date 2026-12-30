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
import time

import own_home

# These look at the shell's scrollback; the full screen is full_pty.py's.
os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = own_home.binary(1)
ROOT = own_home.folder()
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


def is_pager(lines):
    return any('esc back' in line and 'pgup pgdn' in line and ' of ' in line for line in lines)


def wheel_up(row=5):
    tmux('send-keys', '-l', f'\x1b[<64;5;{row}M')
    for _ in range(40):
        time.sleep(0.25)
        if is_pager(screen()):
            return


def rows(word):
    return [number + 1 for number, text in enumerate(screen()) if word in text]


def expect(ok, what):
    if not ok:
        print('FAIL:', what)
        print('\n'.join(screen()))
        own_home.kill_server(SOCK)
        sys.exit(1)
    print('ok  ', what)


tmux('new-session', '-d', '-x', '100', '-y', '30', AGENT, '--load-live', '90')
time.sleep(8)
inline = screen()
expect(any('❯ To agent-0 │' in line for line in inline), 'the prompt is addressed')
keys('Down', 'Down')
expect(any('▸   ● agent-2' in line for line in screen()), 'Down twice focuses the second child')
keys('k')
expect(any('▸   ● agent-1' in line for line in screen()), 'k moves focus up to agent-1')
keys('j')
expect(any('▸   ● agent-2' in line for line in screen()), 'j moves focus down to agent-2')
keys('j', 'j')
expect(any('▸   ● agent-4' in line for line in screen()), 'scrolling past the fold brings agent-4 into view')
expect(any('+ 12 more agents' in line for line in screen()), 'the folded count line stays while scrolling')
keys('k', 'k')
expect(any('▸   ● agent-2' in line for line in screen()), 'k twice returns focus to agent-2')
keys('x')
expect(any('Stop agent-2?' in line and 'y stop' in line for line in screen()), 'x asks')
keys('n')
expect(any('Stop agent-2?' not in line for line in screen()), 'any other key keeps it')
expect(any('▸   ● agent-2' in line for line in screen()), 'the focus is unchanged')
keys('m')
expect(any('❯ To agent-2 ✉ │' in line for line in screen()), 'm opens a mail prompt for the focused agent')
expect(any('esc cancel' in line and 'enter send' in line and 'alt+enter a new line' in line for line in screen()), 'the status line names the mail keys')
keys('x', 'M-Enter', 'y', 'Escape')
expect(any('▸   ● agent-2' in line for line in screen()), 'Esc drops the multiline mail and the list is as it was')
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
expect(any('▸   ● agent-2' in line for line in screen()), 'a press focuses')
click(row)
expect('agent-0 › agent-2' in screen()[0], 'a press on the focused row opens')
click(rows('agent-0')[-1])
expect('agent-0 › agent-2' not in screen()[0], 'a press on main returns')
wheel_up()
expect(is_pager(screen()), 'mouse wheel in inline mode opens the pager')
tmux('send-keys', 'Escape')
for _ in range(40):
    time.sleep(0.25)
    if any('❯ To agent-0 │' in line for line in screen()):
        break
expect(any('❯ To agent-0 │' in line for line in screen()), 'Esc closes the pager back to inline')
own_home.kill_server(SOCK)
print('picker: all checks passed')
