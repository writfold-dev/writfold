"""Report drafts from a terminal (#890), through tmux.

    python3 reports_pty.py path/to/writfold-agent path/to/writfold

A draft made with `kb report draft` is listed under `/reports`; its box shows
the bytes `kb reports show --posted` prints; it is kept, read in the pager,
edited in the operator's editor, and dropped. No request is made and no `gh` is run. Everything, the home
folder too, is in a temporary folder. Exits 1 on the first failure.
"""
import http.server
import os
import subprocess
import sys
import tempfile
import threading
import time

os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = os.path.abspath(sys.argv[1])
WRITFOLD = os.path.abspath(sys.argv[2])
ROOT = tempfile.mkdtemp()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
BIN = os.path.join(ROOT, 'bin')
RAN = os.path.join(ROOT, 'gh-ran')
REQUESTS = []

HOMES = {
    'HOME': f'{ROOT}/home',
    'XDG_CONFIG_HOME': f'{ROOT}/home/config',
    'XDG_STATE_HOME': f'{ROOT}/home/state',
    'XDG_DATA_HOME': f'{ROOT}/home/data',
    'XDG_CACHE_HOME': f'{ROOT}/home/cache',
}
os.environ.update(HOMES)


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        REQUESTS.append(self.path)
        self.send_response(500)
        self.end_headers()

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
put(f'{BIN}/gh', f"#!/bin/sh\ntouch '{RAN}'\nexit 1\n", 0o755)
run('git', 'init', '-q', '-b', 'main')
put(f'{KB}/inventory/assets/.gitkeep', '')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
out = run(WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo', '--task', 'review',
          '--note', 'start')
RUN = next(word for word in out.split() if word.startswith('run-'))
run(WRITFOLD, 'kb', 'report', 'draft', '--about', 'search', '--kind', 'bug',
    '--title', 'A second call returns fewer rows', '--expected', 'Fourteen rows.',
    '--got', 'Nine rows under a whole receipt.')


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-S', '-200')


def fail(what):
    print('FAIL:', what)
    print(screen())
    subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
    sys.exit(1)


def until(word, tries=60):
    for _ in range(tries):
        if word in screen():
            return
        time.sleep(0.25)
    fail(f'never showed: {word}')


def keys(*names):
    for name in names:
        tmux('send-keys', name)
        time.sleep(0.3)


def line(words):
    tmux('send-keys', '-l', words)
    time.sleep(0.4)
    keys('Enter')


EDITOR = f'{BIN}/edit'
put(EDITOR, '#!/bin/sh\nsed -i "s|^Nine rows under a whole receipt.|Eight rows, from $HOME/private.rs.|" "$1"\n', 0o755)
ID = run(WRITFOLD, 'kb', 'reports', 'list').split('report ')[1].split()[0]
POSTED = run(WRITFOLD, 'kb', 'reports', 'show', ID, '--posted')

assignments = ' '.join(f'{name}={value}' for name, value in HOMES.items())
command = (f'{assignments} VISUAL={EDITOR} PATH="{BIN}:$PATH" OPENAI_API_KEY=sk-test-PTY-SENTINEL-0123456789 '
           f'OPENAI_BASE_URL={BASE} "{AGENT}" --kb "{KB}" --run {RUN}')
tmux('new-session', '-d', '-x', '110', '-y', '60', '-c', KB, 'sh', '-c',
     command + '; echo "exit=$?"; sleep 120')
until('1 report draft waits')
line('/reports')
until(ID)
keys('Enter')
until('No, keep the draft')
shown = screen()
for row in POSTED.splitlines():
    if row and row not in shown:
        fail(f'the box does not show what would be posted: {row!r}')
print('ok   the box shows the bytes `reports show` prints')

keys('C-o')
until('as it would be posted')
keys('q')
until('No, keep the draft')
keys('Enter')
until(f'report {ID} kept; nothing was sent')
if 'No, keep the draft' in screen().split('kept; nothing was sent')[-1]:
    fail('the box stayed')
print('ok   read in the pager, then kept')

line('/reports')
until('enter reviews one')
keys('Enter')
until('No, keep the draft')
keys('4', 'Enter')
until('Eight rows, from')
NEW = run(WRITFOLD, 'kb', 'reports', 'show', ID, '--posted')
if 'Eight rows' not in NEW or f'{ROOT}/home/private.rs' in NEW or f'{ROOT}/home/private.rs' in screen():
    fail(f'the edit was not redacted: {NEW}')
for row in NEW.splitlines():
    if row and row not in screen():
        fail(f'the box does not show the new text: {row!r}')
print('ok   edited, redacted again, and shown again')
keys('3', 'Enter')
until(f'report {ID} dropped')
if 'dropped' not in run(WRITFOLD, 'kb', 'reports', 'list'):
    fail('the draft was not dropped')
line('/reports')
until('dropped')
print('ok   dropped, and the list says so')

if REQUESTS or os.path.exists(RAN):
    fail(f'something left: {REQUESTS}, gh ran: {os.path.exists(RAN)}')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
print('ok   no request was made and gh was never run')
