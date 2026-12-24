"""The decision box through a real terminal (#551, #966), through tmux.

    python3 decide.py path/to/writfold-agent

Runs `writfold-agent --load-live --load-decide LOG`, which raises four
requests of four agents at 3 s (a plain command, a long one, one with
escapes, a question), and checks: the box takes the prompt's place and
starts on No; a key typed before it takes keys answers nothing and stays in
the prompt; over that draft a letter only moves; moving answers nothing;
answers are kept, and nothing is sent before Submit on Review; a long
command cannot be allowed before its last row was shown; an escaped command
is shown as text; Other carries its words. Exits 1 on the first failure.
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
        tmux('kill-server')
        sys.exit(1)
    print('ok  ', what)


def shown(word):
    return any(word in line for line in screen())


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
    return any(l.startswith('│  ❯ ' + row) for l in screen())


expect(shown('4 requests') and shown('Review'), 'the box has a tab for each request and Review')
expect(shown('git push origin main'), 'the command is shown whole')
expect(focused('2  No'), 'focus starts on No')
expect(shown('waiting for the operator'), 'the agent row says it waits for the operator')
expect(shown('asked · 2nd in line'), 'a queued agent row says its place')
time.sleep(1.2)  # the key typed above keeps the box from taking keys
keys('y')
expect(answers() == [] and focused('1  Yes'), 'over a draft y only moves to Yes')
keys('Down')
expect(answers() == [] and focused('2  No'), 'Down moves and answers nothing')
keys('C-o')
expect(shown('(the exact bytes)') and shown("why (the agent's words)") and shown('without it'), 'Ctrl+O shows the whole request in the pager')
keys('C-o')
expect(focused('2  No') and answers() == [], 'Ctrl+O again returns to the box, focus kept')
keys('Down', 'Down')
expect(answers() == [] and focused('4  [ ] This command'), 'Down reaches the wider grant')
keys('Escape')
expect(answers() == [] and shown('1 of 4 answered'), 'Esc keeps No; nothing is sent')
expect(shown('--features some-long-feature'), 'the next tab is the long command')
expect(shown('instead  make ~/src/harbor-sdk a work folder'), 'an outside box says what would do instead')
expect(shown('asked each time, unless you answer for this command'), 'and how often it asks')
keys('y', 'Enter')
expect(shown('1 of 4 answered') or shown('2 of 4 answered'), 'the long command is open or refused')
if shown('2 of 4 answered'):
    keys('Left')  # Enter was on No: go back and allow it
keys(*['Down'] * 8)
keys('y', 'Enter')
expect(shown('2 of 4 answered') and answers() == [], 'after reading it, Yes is kept')
expect(shown('\\x1b[2J') and shown('\\u{202e}'), 'a command is shown with its control characters escaped')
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
    keys('Down')
keys('Enter')
got = answers()
expect(len(got) == 4, 'Submit sends the four')
expect(got[0].startswith('1 Refuse') and got[1].startswith('2 Once'), 'No for the first, Yes for the long one')
expect(got[2].startswith('3 Refuse') and 'use git stash' in got[2], 'the words go with the third')
expect(got[3] == '4 chose Picks([2])', 'and the pick with the question')
expect(not shown('Review'), 'no box is left')
expect(any('❯ To' in l and ' y' in l for l in screen()), 'the draft typed before the box came back with the prompt')
tmux('kill-server')
# The same rows on a narrow terminal, where they wrap.
os.remove(LOG)
tmux('new-session', '-d', '-x', '60', '-y', '40', AGENT, '--load-live', '90', '--load-decide', LOG)
wait_for('asks')
time.sleep(1.2)
expect(shown('asked each time, unless you answer for this') and shown('│           command'), 'at 60 columns the scope row wraps whole')
keys('Right')
expect(shown('instead  make ~/src/harbor-sdk a work folder'), 'and the instead row is shown')
tmux('kill-server')
print('decide: all ok')
