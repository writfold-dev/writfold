"""What is left on a plan (#1115), through tmux, with a stand-in `codex`.

    python3 left_pty.py path/to/writfold-agent path/to/writfold

On a ChatGPT plan the status line says what is left of the longest window and
`/usage` opens with a row a window, the saved resets and who said it; `r`
asks again. Codex is told nothing of the project. No address is written to a
file of the session or the record. With Codex hung the turn goes on, and no
process stays after the session. Exits 1 on the first failure.
"""
import http.server
import json
import os
import subprocess
import sys
import threading
import time

import own_home
import re

AGENT = own_home.binary(1)
WRITFOLD = own_home.binary(2)
HERE = os.path.dirname(os.path.abspath(__file__))
TEXT = open(os.path.join(HERE, '..', 'src', 'provider', 'fixtures', 'text.sse'), 'rb').read()
ROOT = own_home.folder()
KB = os.path.join(ROOT, 'kb')
BIN = os.path.join(ROOT, 'bin')
HOME = os.path.join(ROOT, 'home')
STATE = os.path.join(ROOT, 'state')
SOCK = os.path.join(ROOT, 's.sock')
REQUESTS = []
# Whether a hung stand-in's child ran when each request arrived.
ALIVE = []
MINE, THEIRS = 'ada@example.invalid', 'bea@example.invalid'


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        ALIVE.append(alive('child'))
        REQUESTS.append(self.rfile.read(length).decode())
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(TEXT)))
        self.end_headers()
        self.wfile.write(TEXT)

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'


def put(path, text, mode=0o644):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)
    os.chmod(path, mode)


def run(*cmd):
    return subprocess.check_output(cmd, cwd=KB, text=True, stderr=subprocess.STDOUT)


os.makedirs(KB)
os.makedirs(HOME)
run('git', 'init', '-q')
put(f'{KB}/inventory/assets/.gitkeep', '')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
out = run(WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo', '--task', 'review', '--note', 'start')
RUN = next(word for word in out.split() if word.startswith('run-'))

# A ChatGPT sign-in as `/login` stores one, good for a year.
put(f'{HOME}/.config/writfold/auth.json', json.dumps({'version': 1, 'providers': {'openai': {
    'mode': 'chatgpt', 'access_token': 'ACCESS-SENTINEL', 'refresh_token': None,
    'expires_at': int(time.time()) + 31_536_000,
    'client': {'id': 'app', 'subject': 'sub', 'label': MINE, 'plan': True}}}}), 0o600)

now = int(time.time())
ANSWERS = {
    1: {'userAgent': 'writfold/0.174.0 (test)'},
    2: {'requiresOpenaiAuth': True, 'account': {'type': 'chatgpt', 'email': THEIRS, 'planType': 'pro'}},
    3: {'rateLimits': {'planType': 'pro',
                       'primary': {'usedPercent': 18, 'windowDurationMins': 300, 'resetsAt': now + 3600},
                       'secondary': {'usedPercent': 62, 'windowDurationMins': 10080, 'resetsAt': now + 259200}},
        'rateLimitResetCredits': {'availableCount': 2, 'credits': []}},
}
for n, result in ANSWERS.items():
    put(f'{BIN}/{n}', json.dumps({'id': n, 'result': result}) + '\n')
with open(os.path.join(HERE, '..', 'src', 'usage', 'fixtures', 'codex.sh')) as script:
    FAKE = script.read().replace('d=$(dirname "$0")', f'd={BIN}\necho run >>{BIN}/runs')
put(f'{BIN}/codex', FAKE, 0o755)


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p').splitlines()


def fail(what):
    print('FAIL:', what)
    print('\n'.join(screen()))
    subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
    sys.exit(1)


def wait(what, holds, tries=160):
    for _ in range(tries):
        time.sleep(0.25)
        if holds():
            print('ok  ', what)
            return
    fail(what)


def has(word):
    return any(word in row for row in screen())


def keys(*names):
    for name in names:
        tmux('send-keys', name)
        time.sleep(0.3)


def line(words):
    tmux('send-keys', '-l', words)
    time.sleep(0.4)
    keys('Enter')


def runs():
    try:
        return len(open(f'{BIN}/runs').read().splitlines())
    except FileNotFoundError:
        return 0


def alive(name):
    try:
        pid = open(f'{BIN}/{name}').read().strip()
        return open(f'/proc/{pid}/stat').read().rsplit(')', 1)[1].split()[0] != 'Z'
    except (FileNotFoundError, ProcessLookupError):
        return False


def start(session):
    tmux('new-session', '-d', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
         f'HOME={HOME} XDG_CONFIG_HOME={HOME}/.config XDG_STATE_HOME={STATE} PATH={BIN}:$PATH '
         f'OPENAI_BASE_URL={BASE} "{AGENT}" --kb "{KB}" --run {RUN} --session {session} --model openai; '
         'echo "exit=$?"; sleep 120')


def account(email):
    ANSWERS[2]['account']['email'] = email
    put(f'{BIN}/2', json.dumps({'id': 2, 'result': ANSWERS[2]}) + '\n')


def zones():
    try:
        return len(open(f'{BIN}/zones').read().splitlines())
    except FileNotFoundError:
        return 0


# A paint starts no program: this `date` counts the times it is asked the zone.
put(f'{BIN}/date', f'#!/bin/sh\ncase "$*" in *+%z*) echo z >>{BIN}/zones;; esac\n'
    'PATH=/usr/bin:/bin exec date "$@"\n', 0o755)
os.environ.pop('OPENAI_API_KEY', None)
# One address, however it is written.
account(MINE.upper())
start('s-left')
wait('the status line says what is left', lambda: re.search(r'weekly +38% left', '\n'.join(screen())))
print(next(row for row in screen() if re.search(r'weekly +38% left', row)))
if runs() != 1:
    fail('one question for the status line')
before = zones()
if before == 0:
    fail('the zone is asked when the session starts')
line('hello')
time.sleep(1)
wait('the turn ends', lambda: own_home.idle('\n'.join(screen())))
for word in 'painted many times':
    tmux('send-keys', '-l', word)
    time.sleep(0.1)
keys('C-c')
if zones() != before:
    fail(f'painting asked the zone {zones() - before} times')
print('ok   no paint starts date')
if runs() != 1:
    fail('the status line asks at most once in five minutes')
line('/usage')
wait('what is left is first', lambda: has('What is left') and has('38% left') and has('82% left'))
print('\n'.join(screen()[:14]))
if not (has('as Codex said') and has('2 resets')):
    fail('the saved resets and who said it')
if has('the plan Codex is signed in to'):
    fail('one address in other letters is taken for another account')
if has(MINE) or has(MINE.upper()):
    fail('an address is shown whole')
wait('opening it asked', lambda: runs() == 2)
# The question that opening put may still be on its way, and `r` then asks
# nothing: press it until it does.
def asks_again():
    if runs() < 3:
        keys('r')
        time.sleep(1.0)
    return runs() >= 3


wait('r asks again', asks_again)
keys('Escape')
record = open(f'{BIN}/record').read()
if KB in record or 's-left' in record or 'ACCESS-SENTINEL' in record:
    fail('something of the session went to codex')
keys('C-d')
wait('the session ends', lambda: has('--resume s-left') or has('exit=0'))
for folder, _, files in os.walk(ROOT):
    if folder == BIN or folder.startswith(f'{HOME}/.config'):
        continue
    for name in files:
        try:
            body = open(os.path.join(folder, name), 'rb').read()
        except OSError:
            continue
        if MINE.encode() in body or THEIRS.encode() in body:
            fail(f'an address is in {folder}/{name}')
print('ok   no address is written')
tmux('kill-server')
time.sleep(0.5)

# Another account: the screen says whose, and the status line has no number.
account(THEIRS)
asked = runs()
start('s-other')
wait('codex answered', lambda: runs() == asked + 1)
time.sleep(1.0)
line('/usage')
wait('the screen keeps its numbers', lambda: has('38% left'))
if not (has('b…@example.invalid') and has('a…@example.invalid')) or has(THEIRS):
    fail('whose plan it is, shortened')
keys('Escape')
wait('the session is back', lambda: has('esc esc rewind'))
if re.search(r'weekly +!? *\d+% left', '\n'.join(screen())):
    fail("another account's share is on the status line")
print('ok   the status line has no number of another account')
keys('C-d')
wait('the session ends', lambda: has('--resume s-other') or has('exit=0'))
tmux('kill-server')
time.sleep(0.5)

# Codex hangs: the turn does not wait for it, and it does not outlive the
# session. A request that arrives while the hung process still runs did not
# wait for it. On a loaded machine the five seconds of the limit can pass
# first, which proves nothing either way: try again.
put(f'{BIN}/hang', '')
for attempt in range(4):
    for name in ('child', 'pid'):
        if os.path.exists(f'{BIN}/{name}'):
            os.remove(f'{BIN}/{name}')
    start(f's-hang{attempt}')
    wait('the session is up', lambda: has('esc esc rewind'))
    wait('codex was run', lambda: os.path.exists(f'{BIN}/child'))
    before = len(REQUESTS)
    ALIVE.clear()
    line('hello again')
    wait('the request', lambda: len(REQUESTS) > before)
    time.sleep(1)
    wait('the turn ends', lambda: own_home.idle('\n'.join(screen())))
    if re.search(r'weekly +!? *\d+% left', '\n'.join(screen())):
        fail('a number with nothing stated')
    keys('C-d')
    wait('the session ends', lambda: has(f'--resume s-hang{attempt}') or has('exit=0'))
    wait('no process is left', lambda: not alive('child') and not alive('pid'))
    tmux('kill-server')
    time.sleep(0.5)
    if ALIVE[0]:
        print('ok   the turn did not wait for codex')
        break
else:
    print('FAIL: every request waited until codex was stopped')
    sys.exit(1)
