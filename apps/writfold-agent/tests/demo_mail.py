"""The demo's reviewer can be mailed and stopped from a real terminal (#528).

    python3 demo_mail.py path/to/writfold-agent

Runs `writfold-agent --demo` in a tmux pane. The demo waits while the
reviewer is at work: `Down Down Down m`, a line and Enter queue mail that the
reviewer's next request carries; in a second run `x y` stops it. Exits 1 on
the first failure.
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
        # The demo holds once two children are done and the reviewer works.
        for _ in range(160):
            time.sleep(0.25)
            done = [line for line in self.screen() if '✓ tester' in line or '✓ docs' in line]
            if len(done) == 2:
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
for word in ('~/demo/loader', '62% left', 'demo-small·low', 'demo-medium·high'):
    mail.expect(mail.has(word), f'the demo shows {word}')
mail.keys('Down', 'Down', 'Down', 'm')
mail.keys('also check TIMEOUT_MS=-1', literal=True)
mail.expect(mail.has('To reviewer ✉'), 'm opens a mail line for the reviewer')
mail.keys('Enter', 'Enter')
time.sleep(2)
mail.expect(mail.has('queued: delivered with reviewer') or mail.has('delivered with this request'),
            'the mail is queued and carried by the reviewer\'s next request')
mail.expect(mail.has('delivered with this request'), 'the second host block is shown')
own_home.kill_server(mail.sock)

stop = Pane('stop.sock')
stop.keys('Down', 'Down', 'Down', 'x')
stop.expect(stop.has('Stop reviewer?'), 'x asks')
stop.keys('y')
time.sleep(2)
stop.expect(stop.has('✗ reviewer') and stop.has('stopped by you'), 'y stops the reviewer')
own_home.kill_server(stop.sock)
print('demo mail: all checks passed')
