"""The decision box through a real terminal (#551, #966), through tmux.

    python3 decide.py path/to/writfold-agent

Runs `writfold-agent --load-live --load-decide LOG`, which raises four
requests of four agents at 3 s (a plain command, a long one, one with
escapes, a question), and checks: the box takes the prompt's place and
starts on No; a key typed before it takes keys answers nothing and stays in
the prompt; over that draft a letter only moves; moving answers nothing;
answers are kept, and nothing is sent before Submit on Review; a long
command cannot be allowed before its last row was shown; an escaped command
is shown as text; Other carries its words. In a second session a pause in
the middle of a word gives the box the keyboard: the dropped letters are
counted and ctrl+g gives the keyboard back (#1504). Then a script of 40 lines at 80x24
and at 120x50: Up, Down and Enter mean what they mean on a short command, and
no yes is taken before the last row (#1309). Exits 1 on the first failure.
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
LOG = os.path.join(ROOT, 'answers.log')


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p').splitlines()


def keys(*names):
    for name in names:
        # Each question that opens by itself waits: with a draft for ctrl+g,
        # which is pressed here as the operator would.
        if shown(own_home.WAITS) and name != 'C-g':
            tmux('send-keys', 'C-g')
            time.sleep(0.6)
        tmux('send-keys', name)
        time.sleep(0.6)


def text(*words):
    tmux('send-keys', '-l', ''.join(words))
    time.sleep(0.6)


def answers():
    return open(LOG).read().splitlines() if os.path.exists(LOG) else []


def expect(ok, what):
    if not ok:
        print('FAIL:', what)
        print('\n'.join(screen()))
        print('answers:', answers())
        own_home.kill_server(SOCK)
        sys.exit(1)
    print('ok  ', what)


def shown(word):
    return any(word in line for line in screen())


def prompt_holds(words):
    return any(l.startswith('❯') and l.rstrip().endswith(words) for l in screen())


def wait_for(word, seconds=10):
    end = time.time() + seconds
    while time.time() < end:
        if shown(word):
            return
        time.sleep(0.1)


tmux('new-session', '-d', '-x', '100', '-y', '40', AGENT, '--load-live', '90', '--load-decide', LOG)
time.sleep(2.5)
# Before the box exists the keys are the prompt's.
text('y')
wait_for('asks')
def focused(row):
    return any(l.startswith('│  ▸ ' + row) for l in screen())


expect(shown('4 requests') and shown('Review'), 'the box has a tab for each request and Review')
expect(shown('git push origin main'), 'the command is shown whole')
expect(focused('[2] NO'), 'focus starts on No')
expect(shown('waiting for the operator'), 'the agent row says it waits for the operator')
expect(shown('asked · 2nd in line'), 'a queued agent row says its place')
time.sleep(1.5)
expect(shown(own_home.WAITS), 'over a draft the box waits for ctrl+g')
keys('y')
expect(answers() == [] and focused('[1] YES'), 'over a draft y only moves to Yes')
keys('Down')
expect(answers() == [] and focused('[2] NO'), 'Down moves and answers nothing')
keys('C-o')
expect(shown('(the exact bytes)') and shown("why (the agent's words)") and shown('without it'), 'Ctrl+O shows the whole request in the pager')
keys('C-o')
expect(focused('[2] NO') and answers() == [], 'Ctrl+O again returns to the box, focus kept')
keys('Down', 'Down')
expect(answers() == [] and focused('4  [ ] This command'), 'Down reaches the wider grant')
keys('Escape')
expect(answers() == [] and shown('1 of 4 answered'), 'Esc keeps No; nothing is sent')
expect(shown('--features some-long-feature'), 'the next tab is the long command')
expect(shown('asked each time, unless you answer for this exact command'), 'and how often it asks')
expect(shown('after the last row'), 'over the prompt a window of it is shown')
keys('C-g')
expect(not shown('after the last row'), 'on 40 rows of screen the whole of it is shown')
keys('y', 'Enter')
expect(shown('2 of 4 answered') and answers() == [], 'after reading it, Yes is kept')
expect(shown('\\x1b[2J') and shown('\\u{202e}'), 'a command is shown with its control characters escaped')
expect(shown('instead  make ~/src/harbor-sdk a work folder'), 'an outside box says what would do instead')
keys('o')
text('use git stash')
keys('Enter')
expect(shown('3 of 4 answered') and answers() == [], 'Other carries its words, kept')
expect(shown('Which default') and focused('1  1 ms') and shown('type an answer'), 'a question starts on its first row')
keys('2', 'Enter')
expect(shown('4 answers are ready. Nothing has been sent.') and answers() == [], 'Review shows four kept answers')
for _ in range(40):  # a Review taller than the terminal is read to its end
    if not shown('before you can submit'):
        break
    keys('NPage')
keys('Enter')
got = answers()
expect(len(got) == 4, 'Submit sends the four')
expect(got[0].startswith('1 Refuse') and got[1].startswith('2 Once'), 'No for the first, Yes for the long one')
expect(got[2].startswith('3 Refuse') and 'use git stash' in got[2], 'the words go with the third')
expect(got[3] == '4 chose Picks([2])', 'and the pick with the question')
expect(not shown('Review'), 'no box is left')
expect(any('❯ To' in l and ' y' in l for l in screen()), 'the draft typed before the box came back with the prompt')
own_home.kill_server(SOCK)

# A pause in the middle of a word gives the box nothing. ctrl+g does: the
# letters that are none of its keys are counted (#1504), and ctrl+g gives the
# keyboard back.
os.remove(LOG)
tmux('new-session', '-d', '-x', '100', '-y', '40', AGENT, '--load-live', '90', '--load-decide', LOG)
time.sleep(2.5)
text('half a wor')
wait_for('asks')
time.sleep(1.6)
text('d')
expect(prompt_holds('half a word') and shown(own_home.WAITS), 'a pause in a word gives the box nothing')
keys('C-g')
text('dish')
expect(shown('4 letters dropped') and shown('ctrl+g to the prompt'), 'the box counts the letters it dropped')
keys('C-g')
expect(shown(own_home.WAITS) and not shown('dropped'), 'ctrl+g gives the keyboard back')
text('s')
expect(answers() == [], 'and nothing was answered')
for _ in range(4):  # one No for each request, then Submit
    keys('Escape')
for _ in range(40):
    if not shown('before you can submit'):
        break
    keys('NPage')
keys('Enter')
expect(len(answers()) == 4 and prompt_holds('half a words'), 'the draft is as it was, with what was typed after')
own_home.kill_server(SOCK)
# The same rows on a narrow terminal, where they wrap.
os.remove(LOG)
tmux('new-session', '-d', '-x', '60', '-y', '40', AGENT, '--load-live', '90', '--load-decide', LOG)
wait_for('Review')
time.sleep(1.2)
expect(shown('asked each time, unless you answer for this') and shown('│           exact command'), 'at 60 columns the scope row wraps whole')
keys('Right', 'Right')
expect(shown('instead  make ~/src/harbor-sdk a work folder'), 'and the instead row is shown')
own_home.kill_server(SOCK)


def a_script(width, height):
    """A 40-line here-document as the open request, on a screen of this size."""
    os.environ['WRITFOLD_LOAD_SCRIPT'] = '40'
    if os.path.exists(LOG):
        os.remove(LOG)
    time.sleep(0.5)  # the server killed before may still be leaving its socket
    tmux('new-session', '-d', '-x', width, '-y', height, AGENT, '--load-live', '90', '--load-decide', LOG)
    wait_for('Review')
    time.sleep(1.2)
    keys('Right')
    time.sleep(0.6)


def rows_shown():
    return sum('step_' in line for line in screen())


for width, height in [('80', '24'), ('120', '50')]:
    size = f'{width}x{height}'
    a_script(width, height)
    expect(focused('[2] NO') and shown('after the last row'), f'{size}: Yes says why it is off')
    first = rows_shown()
    expect(first == 5 if height == '24' else first > 12, f'{size}: the window uses the height ({first} rows)')
    keys('Up')
    expect(focused('[1] YES'), f'{size}: Up moves to Yes')
    keys('Down')
    expect(focused('[2] NO'), f'{size}: Down moves to No')
    keys('Up', 'Enter')
    expect(focused('[1] YES') and not shown('step_01') and not shown('✓ agent-2'), f'{size}: Enter on Yes shows the next rows')
    presses = 1
    while shown('after the last row') and presses < 12:
        keys('Enter')
        presses += 1
    expect(shown('step_40') and not shown('✓ agent-2'), f'{size}: {presses} presses reach the last row and answer nothing')
    keys('Enter')
    expect(shown('✓ agent-2'), f'{size}: then Enter keeps Yes')
    own_home.kill_server(SOCK)

# Read in the pager, the command is read.
a_script('80', '24')
keys('C-o')
keys('G')
keys('C-o')
expect(not shown('after the last row'), 'read to its end in the pager, Yes is on')
keys('y', 'Enter')
expect(shown('✓ agent-2'), 'and Enter keeps it')
own_home.kill_server(SOCK)
print('decide: all ok')
