"""Skills named in a prompt with `/` (#1669) in a real session, through tmux.

    python3 skill_words_pty.py path/to/writfold-agent path/to/writfold

The list opens under a `/` in the middle of a text, on a later line and
after a paste, and not in a path or an address. What is marked is what is
loaded: once, before the request of its prompt, and not when it is held.
Typed into a running turn it goes with the next request, and a skill that
has gone is said.
"""
import http.server
import json
import os
import re
import subprocess
import sys
import threading
import time

import own_home

os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = own_home.binary(1)
WRITFOLD = own_home.binary(2)
HERE = os.path.dirname(os.path.abspath(__file__))
STREAM = open(os.path.join(HERE, '..', 'src', 'provider', 'fixtures', 'text.sse'), 'rb').read()
ROOT = own_home.folder()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
REQUESTS = []
SLOW = threading.Event()


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        REQUESTS.append(self.rfile.read(int(self.headers.get('Content-Length', '0'))).decode())
        if SLOW.is_set():
            SLOW.clear()
            time.sleep(6)
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(STREAM)))
        self.end_headers()
        self.wfile.write(STREAM)

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)


def run(*cmd):
    return subprocess.check_output(cmd, cwd=KB, text=True, stderr=subprocess.STDOUT)


def skill_file(name):
    return f'{KB}/.writfold/skills/{name}.toml'


os.makedirs(KB)
run('git', 'init', '-q')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/src/a.rs', 'one\n')
for name in ('review', 'deep-review', 'notes', 'tidy-map', 'status'):
    put(skill_file(name), f'schema = "writfold-skill/1"\nid = "{name}"\n'
                          f'instructions = "SENTINEL-{name}.\\n"\n')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
RUN = next(word for word in run(WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo', '--task',
                                'review', '--note', 'start').split() if word.startswith('run-'))


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-S', '-200').splitlines()


def fail(what):
    print('FAIL:', what)
    print('\n'.join(screen()))
    own_home.kill_server(SOCK)
    sys.exit(1)


def wait(what, holds, tries=240):
    for _ in range(tries):
        time.sleep(0.25)
        if holds(screen()):
            print('ok  ', what)
            return
    fail(what)


def shows(text):
    return lambda rows: any(text in row for row in rows)


def lacks(text):
    return lambda rows: not any(text in row for row in rows)


def keys(text):
    tmux('send-keys', '-l', text)


def press(*names):
    tmux('send-keys', *names)


def paste(text):
    tmux('set-buffer', text)
    tmux('paste-buffer', '-p')


HOST = ('38;2;169;180;244', '\x1b[94m')


def toned(word, last=1):
    """Whether the last row with `word` on the screen, or the one `last` from
    the end, has it in the host tone."""
    found = [None] * last
    for row in tmux('capture-pane', '-p', '-e').splitlines():
        at = row.rfind(word)
        if at >= 0:
            runs = re.findall(r'(?:\x1b\[[\d;]*m)+', row[:at]) or ['']
            found.append(any(code in runs[-1] for code in HOST))
    return found[-last]


def clear():
    press('C-c')
    wait('the prompt is empty', lambda rows: LIST not in '\n'.join(rows)
         and any(row.strip() == '❯' for row in rows))


def idle(what):
    time.sleep(1)
    wait(what, lambda rows: own_home.idle('\n'.join(rows)))
    time.sleep(0.5)


def sent(what):
    """Send the prompt and give the request it made."""
    before = len(REQUESTS)
    press('Enter')
    wait(what, lambda rows: len(REQUESTS) > before)
    idle('the turn ended')
    return REQUESTS[-1]


def loads(name):
    """How often the last request holds the skill's instructions."""
    return REQUESTS[-1].count(f'SENTINEL-{name}')


def frame(what):
    rows = [row.rstrip() for row in screen() if row.strip()]
    print(f'--- {what}')
    print('\n'.join(rows[-16:]))


LIST = 'skills · enter picks'


def start(width, *how, env=''):
    tmux('new-session', '-d', '-x', str(width), '-y', '50', '-c', KB, 'sh', '-c',
         f'{env} OPENAI_API_KEY=sk-test OPENAI_BASE_URL={BASE} '
         f'"{AGENT}" --kb "{KB}" --run {RUN} {" ".join(how)} --model openai; echo "exit=$?"; sleep 120')
    wait('the session is up', shows('ESC×2 rewind'))


start(120, '--session', 's-words')

# Where the list opens, and where it does not.
for text in ('see src/a.rs or a/b, 1/2', 'at https://example.org/review now', 'in /home/u/review.rs'):
    keys(text)
    time.sleep(0.6)
    if not lacks(LIST)(screen()):
        fail(f'a list stands under {text!r}')
    clear()
keys('look with /rev')
wait('the list opens in the middle', shows(LIST))
frame('the list, dark, 120')
press('Down')
wait('Down moves', shows('▸ /deep-review'))
press('Up')
wait('Up moves back', shows('▸ /review'))
press('Tab')
wait('Tab takes it and the rest stays', shows('look with /review'))
if toned('/review') is not True:
    fail('the taken skill is not marked')
keys('then plain /reviewer and /review/x')
time.sleep(0.6)
if toned('/reviewer') or toned('/review/x'):
    fail('a word that names no skill is marked')
press('M-Enter')
keys('and /no')
wait('the list opens on the second line', shows('▸ /notes'))
press('Enter')
wait('Enter takes it and sends nothing', shows('and /notes'))
if REQUESTS:
    fail('Enter on a row sent the prompt')
keys('and /review twice')
sent('the prompt goes')
if (loads('review'), loads('notes'), loads('deep-review')) != (1, 1, 0):
    fail('the request does not hold each named skill once')
if toned('/notes') is not True:
    fail('the sent prompt is not marked as it was typed')
frame('sent')

keys('once more /review ')
sent('a held skill is named again')
if loads('review') != 1:
    fail('a skill the conversation holds was loaded again')

# Text: a paste. Esc closes the list and changes nothing that acts.
paste('pasted /deep-review here')
wait('the paste stands', shows('pasted /deep-review here'))
if toned('/deep-review') or not lacks(LIST)(screen()):
    fail('a pasted word acts')
keys(' /tid')
wait('the list opens after a paste', shows('▸ /tidy-map'))
press('Escape')
wait('Esc closes it', lacks(LIST))
keys('y')
wait('a letter opens it again', shows('▸ /tidy-map'))
press('Escape')
wait('Esc closes it again', lacks(LIST))
clear()
paste('pasted /deep-review here')
sent('text goes as text')
if loads('deep-review') or loads('tidy-map'):
    fail('text loaded a skill')

# A command acts only at the start, and says so elsewhere.
keys('what is /stat')
wait('a command is shown dimmed under the skill of its name', shows('at the start of a prompt'))
frame('a command in the middle')
clear()
keys('/status')
time.sleep(0.6)
# The last one on the screen is the row of the command list.
if toned('/status', 2) is not True:
    fail('the word of a command is not marked')
clear()

# Letters that only stand in order in a skill are not an offer.
keys('list /tmp')
time.sleep(0.6)
if not lacks(LIST)(screen()):
    fail('/tmp offers tidy-map')
clear()

# Typed into a running turn: with the next request.
SLOW.set()
keys('take your time')
press('Enter')
wait('the slow turn runs', lambda rows: not SLOW.is_set())
keys('now /deep-r')
wait('the list opens over a turn', shows('▸ /deep-review'))
press('Tab')
wait('the pick stands', shows('now /deep-review'))
before = len(REQUESTS)
press('Enter')
wait('it goes with the next request', lambda rows: len(REQUESTS) > before)
idle('the turn ended')
if loads('deep-review') != 1:
    fail('the skill named during a turn is not in the next request')

ledger = [json.loads(line) for line in open(f'{KB}/.git/writfold/sessions/s-words.jsonl')]
found = [line['subject'] for line in ledger if line['kind'] == 'skill']
if sorted(found) != ['deep-review', 'notes', 'review']:
    fail(f'the ledger has other loads: {found}')
print('ok   one ledger line for each load')

# Gone between the typing and the sending.
keys('last /tidy-map ')
wait('it is typed', shows('last /tidy-map'))
os.remove(skill_file('tidy-map'))
before = len(REQUESTS)
press('Enter')
wait('a row says which', shows('/tidy-map stays text; not loaded'))
# The pin of the session's policy holds the declared skills: with one gone it
# refuses every prompt, named skill or not, and says what to do.
wait('the pin answers the prompt', shows('the policy pinned at session start no longer holds'))
time.sleep(1)
if any('SENTINEL-tidy-map' in body for body in REQUESTS) or len(REQUESTS) != before:
    fail('a skill that is gone was loaded')
frame('gone')
own_home.kill_server(SOCK)
run('git', 'checkout', '-q', '--', '.')
time.sleep(0.5)

for width, env in ((80, 'WRITFOLD_THEME=light'), (80, 'NO_COLOR=1'), (120, 'WRITFOLD_THEME=light')):
    start(width, '--session', f's-{width}-{env[:2]}', env=env)
    keys('look with /rev')
    wait('the list opens', shows('▸ /review'))
    frame(f'{env}, {width}')
    if any(len(row) > width for row in screen()):
        fail('a row is wider than the terminal')
    press('Tab')
    wait('the pick stands', shows('look with /review'))
    if env.startswith('NO') and toned('/review') is not False:
        fail('a skill is coloured under NO_COLOR')
    own_home.kill_server(SOCK)
    time.sleep(0.5)
print('PASS')
