"""The demo's reviewer can be mailed and stopped from a real terminal (#528).

    python3 demo_mail.py path/to/writfold-agent

Runs `writfold-agent --demo` in a tmux pane. The demo waits while the
reviewer is at work (after tester and docs have finished and left the live
fleet strip): `Down m`, a line and Enter queue mail that the reviewer's next
request carries; in a second run `x y` stops it. Exits 1 on the first failure.
"""
import os
import subprocess
import sys
import time

import own_home

AGENT = own_home.binary(1)
ROOT = own_home.folder()


class Pane:
    def __init__(self, name):
        self.sock = os.path.join(ROOT, name)
        self.tmux('new-session', '-d', '-x', '100', '-y', '30', AGENT, '--demo')
        # The demo holds once two children (tester, docs) are done and only the
        # reviewer still works in the live fleet strip (#1906).
        for _ in range(160):
            time.sleep(0.25)
            lines = self.screen()
            has_reviewer = any('● reviewer' in line for line in lines)
            gone = not any('● tester' in line or '● docs' in line for line in lines)
            done = any('waiting on reviewer' in line for line in lines)
            if has_reviewer and gone and done:
                break
        time.sleep(0.5)

    def tmux(self, *args):
        return subprocess.check_output(['tmux', '-S', self.sock, '-f', '/dev/null', *args], text=True)

    def screen(self):
        return self.tmux('capture-pane', '-p').splitlines()

    def keys(self, *names, literal=False):
        for name in names:
            self.tmux('send-keys', *(['-l'] if literal else []), name)
            time.sleep(0.8)

    def expect(self, ok, what):
        if not ok:
            print('FAIL:', what)
            print('\n'.join(self.screen()))
            own_home.kill_server(self.sock)
            sys.exit(1)
        print('ok  ', what)

    def has(self, word):
        return any(word in line for line in self.screen())


mail = Pane('mail.sock')
for word in ('~/demo/loader', '62%', 'demo-medium·high'):
    mail.expect(mail.has(word), f'the demo shows {word}')
mail.expect(not mail.has('✓ tester') and not mail.has('✓ docs'),
            'finished children leave the live fleet strip immediately')
# Draft text at the main prompt must survive composing mail (on Esc and Enter).
mail.keys('keep main draft', literal=True)
mail.expect(mail.has('keep main draft'), 'main prompt holds its draft')
mail.keys('Down', 'm')
mail.expect(mail.has('To reviewer ✉'), 'm opens a mail prompt for the reviewer')
mail.expect(mail.has('esc cancel') and mail.has('enter send'), 'mail status line names mail keys')
mail.keys('drop line one', literal=True)
mail.keys('M-Enter')
mail.keys('drop line two', literal=True)
mail.keys('Escape')
mail.expect(mail.has('keep main draft'), 'Esc cancels mail and brings the main draft back')

# Compose a 3-line message using Alt+Enter and Ctrl+J; Up/Down stay inside it.
mail.keys('m', 'Up')
mail.keys('also check TIMEOUT_MS=-1', literal=True)
mail.keys('M-Enter')
mail.keys('check tests/data/torn.idx', literal=True)
mail.keys('C-j')
mail.keys('report the exact line', literal=True)
mail.keys('Up', 'Down')
for line in ('also check TIMEOUT_MS=-1', 'check tests/data/torn.idx', 'report the exact line'):
    mail.expect(mail.has(line), f'multiline mail prompt shows {line!r}')
mail.keys('Enter')
mail.expect(mail.has('keep main draft'), 'sending mail restores the main prompt draft')
# Open the focused reviewer transcript to verify all three lines arrived intact.
mail.keys('Enter')
time.sleep(2)
mail.expect(mail.has('queued: delivered with reviewer') or mail.has('delivered with this request'),
            'the mail is queued and carried by the reviewer\'s next request')
mail.expect(mail.has('delivered with this request'), 'the second host block is shown')
for line in ('also check TIMEOUT_MS=-1', 'check tests/data/torn.idx', 'report the exact line'):
    mail.expect(mail.has(line), f'reviewer transcript shows {line!r}')
own_home.kill_server(mail.sock)

stop = Pane('stop.sock')
stop.keys('Down', 'x')
stop.expect(stop.has('Stop reviewer?'), 'x asks')
stop.keys('y')
time.sleep(2)
stop.expect(not stop.has('● reviewer') and not stop.has('✗ reviewer'),
            'y stops the reviewer and retires it from the live fleet strip')
own_home.kill_server(stop.sock)
print('demo mail: all checks passed')
