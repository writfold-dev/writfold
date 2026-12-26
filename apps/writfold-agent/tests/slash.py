"""The composer's command menu through a real terminal, through tmux.

    python3 slash.py path/to/writfold-agent

Runs `writfold-agent --load-live 60 --load-decide LOG` (which gives the
scene a session approval and a spent one) and checks: a leading `/` opens
the menu under the prompt; Down selects the revoke; Esc closes the menu and
keeps the text; typing opens it again; Enter on `/approvals` lists the
approvals with their digests and empties the prompt; a revoke says what it
did; a line that is no command says so and is not sent. Exits 1 on the
first failure.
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
SOCK = os.path.join(ROOT, 's.sock')
LOG = os.path.join(ROOT, 'answers.log')


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen(history=False):
    args = ['capture-pane', '-p'] + (['-S', '-'] if history else [])
    return tmux(*args).splitlines()


def keys(*names):
    for name in names:
        tmux('send-keys', name)
        time.sleep(0.4)


def text(words):
    tmux('send-keys', '-l', words)
    time.sleep(0.4)


def expect(ok, what):
    if not ok:
        print('FAIL:', what)
        print('\n'.join(screen(True)[-40:]))
        own_home.kill_server(SOCK)
        sys.exit(1)
    print('ok  ', what)


def shown(word, history=False):
    return any(word in line for line in screen(history))


def prompt():
    for line in screen():
        if line.startswith('❯'):
            body = line[2:]
            if body.startswith('To ') and '│' in body:
                body = body.split('│', 1)[1][1:]
            return body.rstrip()
    return None


tmux('new-session', '-d', '-x', '100', '-y', '40', AGENT, '--load-live', '60', '--load-decide', LOG)
time.sleep(4.5)  # the decide mode raises its requests, and the approvals, at 3 s
# The four requests the mode raises: each kept as No, then sent on Review.
for _ in range(40):
    if shown(own_home.WAITS):
        own_home.box_takes_keys(screen)
    if not shown('\u2191\u2193 move'):
        break
    if shown('before you can submit'):
        keys('PageDown')
    else:
        keys('Enter' if shown('Submit') else 'Escape')
text('/')
expect(shown('/help') and shown('the approvals given'), 'a slash opens the list')
expect(shown('tab complete'), 'the status line names the keys of the list')
expect(not shown('revoke 1'), 'the revokes wait for /approvals')
keys('Escape')
expect(not shown('the approvals given'), 'Esc closes the menu')
expect(prompt() == '/', 'Esc keeps the text')
text('a')
expect(shown('the approvals given'), 'typing opens the menu again')
keys('Tab')
expect(prompt() == '/approvals', 'Tab completes the command')
expect(shown('/approvals revoke 1'), 'the menu offers a revoke of the session approval')
expect(not shown('/approvals revoke 2'), 'a spent approval is not offered for revoke')
keys('Enter')
expect(prompt() == '', 'Enter runs the command and empties the prompt')
expect(shown('sha256:aa11', True) and shown('sha256:bb22', True), 'the approvals are listed with their digests')
text('/approvals ')
keys('Enter')
expect(shown('approval 1 revoked', True), 'the revoke says what it did')
text('/nope')
keys('Enter')
expect(shown('/nope is not a command'), 'a line that is no command says so')
text('/help')
keys('Enter')
expect(shown('At the prompt') and shown('rows 1–'), '/help opens the pager at its top')
keys('q')
expect(not shown('At the prompt') and prompt() == '', 'q closes it')
text('/home/u/x.rs fails')
expect(not shown('tab complete'), 'a path opens no list')
keys('C-c')
# One write: the input thread has Tab, Enter and the rest before the loop has
# answered any. It waits, so the command does not come back over them (#1500).
text('/appro\t\rtyped')
keys('z')
expect(prompt() == 'typedz', 'what follows Tab and Enter in one write is all that is left')
keys('C-c')
own_home.kill_server(SOCK)
print('all ok')
