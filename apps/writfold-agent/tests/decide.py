"""The decision box through a real terminal (#551), through tmux.

    python3 decide.py path/to/writfold-agent

Runs `writfold-agent --load-live --load-decide LOG`, which raises three
requests at 3 s (a plain command, a long one, one with escapes), and
checks: the box takes the prompt's place and starts on No; keys typed
before it is armed do not answer it and are not lost to the prompt; moving
answers nothing; a digit answers the request in front and the next box
opens; a long command cannot be allowed before its last row was shown; an
escaped command is shown as text; the typed row carries its words; Esc is
No. Exits 1 on the first failure.
"""
import os
import subprocess
import sys
import tempfile
import time

# These look at the shell's scrollback; the full screen is full_pty.py's.
os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = os.path.abspath(sys.argv[1])
ROOT = tempfile.mkdtemp()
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
expect(shown('1 of 4'), 'the box is open and says 1 of 4')
expect(shown('git push origin main'), 'the command is shown whole')
expect(shown('3. No') and any(l.startswith('│ ❯ 3. No') for l in screen()), 'focus starts on No')
expect(shown('waiting for the operator'), 'the agent row says it waits for the operator')
expect(shown('asked · 2nd in line'), 'a queued agent row says its place')
expect(answers() == [], 'nothing was answered by the early key')
# The key was typed before the box was armed or while it was not yet
# drawn; once armed, moving answers nothing.
time.sleep(0.5)
keys('Up')
expect(answers() == [] and any(l.startswith('│ ❯ 2.') for l in screen()), 'Up moves and answers nothing')
keys('C-o')
expect(shown('(the exact bytes)') and shown("why (the agent's words)") and shown('without it'), 'Ctrl+O shows the whole request in the pager')
expect(answers() == [], 'reading the request answers nothing')
keys('C-o')
expect(shown('1 of 4') and any(l.startswith('│ ❯ 2.') for l in screen()), 'Ctrl+O again returns to the box, focus kept')
keys('Down', 'Down')
expect(answers() == [] and any(l.startswith('│ ❯ 4.') for l in screen()), 'Down moves to the typed row')
keys('Escape')
expect(len(answers()) == 1 and answers()[0].startswith('1 Refuse'), 'Esc is No for request 1')
wait_for('of 3')
expect(shown('--features some-long-feature'), 'the next request opens with its long command')
keys('y')
expect(len(answers()) == 1, 'y does not allow a command whose end was not shown')
keys(*['Down'] * 7)
keys('1')
expect(len(answers()) == 2 and answers()[1].startswith('2 Once'), 'after reading it, 1 allows it once')
wait_for('of 2')
expect(shown('\\x1b[2J') and shown('\\u{202e}'), 'a command is shown with its control characters escaped')
keys('Tab')
text('use git stash')
keys('Enter')
last = answers()[-1]
expect(last.startswith('3 Refuse') and 'use git stash' in last, 'the typed row carries its words')
wait_for('Which default')
expect(shown('1. 1 ms') and shown('type an answer'), 'a question shows its options and a typed row')
expect(any(l.startswith('│ ❯ 1. 1 ms') for l in screen()), 'a question starts on its first row')
keys('2')
expect(answers()[-1] == '4 chose Picks([2])', 'a digit picks that option and confirms it')
expect(not shown('asks'), 'no box is left')
expect(any('❯ To' in l and l.split('│')[0].rstrip().endswith('y') or ('❯ To' in l and ' y' in l) for l in screen()), 'the draft typed before the box came back with the prompt')
tmux('kill-server')
print('decide: all ok')
