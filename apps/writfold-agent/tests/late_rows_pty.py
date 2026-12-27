"""Files that are found late under `@` (#1703), through tmux.

    python3 late_rows_pty.py path/to/writfold-agent path/to/writfold

In a tree that takes a while to walk: Enter straight after a word, before
the first walk ends, sends nothing, and picks the file when it is found in
time. A file that ranks first and is found by a second walk goes in above
the row in focus: the focus stays, and Enter takes the row it was on. The
witness is what the provider was sent. Exits 1 on the first failure.
"""
import http.server
import os
import subprocess
import sys
import threading
import time

import own_home

os.environ['WRITFOLD_SCREEN'] = 'inline'
AGENT, WRITFOLD = own_home.binary(1), own_home.binary(2)
FIXTURES = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'src', 'provider', 'fixtures')
TEXT = open(f'{FIXTURES}/text.sse', 'rb').read()
ROOT = own_home.folder()
KB, SOCK = f'{ROOT}/kb', f'{ROOT}/s.sock'
FOLDERS, EACH = 200, 200
REQUESTS = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        REQUESTS.append(self.rfile.read(int(self.headers.get('Content-Length', '0'))).decode())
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


def put(path, text=''):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)


def run(*cmd):
    return subprocess.check_output(cmd, cwd=KB, text=True, stderr=subprocess.STDOUT)


put(f'{KB}/inventory/assets/.gitkeep')
run('git', 'init', '-q')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
RUN = next(word for word in run(WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo',
                                '--task', 'review', '--note', 'start').split() if word.startswith('run-'))
for folder in range(FOLDERS):
    os.makedirs(f'{KB}/d{folder:03}')
    for file in range(EACH):
        open(f'{KB}/d{folder:03}/f{file:03}.txt', 'w').close()
for name in ('zq1x', 'zq2x'):
    put(f'{KB}/d000/{name}_longer_name.txt', f'{name} OLD\n')


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p')


def fail(what):
    print('FAIL:', what)
    print(screen())
    sys.exit(1)


def until(ok, what, seconds=30):
    end = time.monotonic() + seconds
    while not ok():
        if time.monotonic() > end:
            fail(f'never: {what}')
        time.sleep(0.02)




tmux('new-session', '-d', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
     f'OPENAI_API_KEY=k OPENAI_BASE_URL={BASE} "{AGENT}" --kb "{KB}" --run {RUN} '
     f'--session s-late --model openai; echo "exit=$?"; sleep 60')
until(lambda: 'for commands' in screen() and '❯' in screen(), 'the prompt')
time.sleep(0.5)

# In one write: no walk of this tree ends between the word and Enter.
tmux('send-keys', '-l', 'see @zq1x', ';', 'send-keys', 'Enter')
# Either the row came in time and was taken, or the draft stands and it is
# said why. That note ends with the walk: it is looked for as it comes.
taken = lambda: '@d000/zq1x_longer_name.txt' in screen()
until(lambda: taken() or 'still being listed' in screen(), 'a word on what Enter did')
time.sleep(1.5)
if REQUESTS:
    fail('a prompt was sent half typed')
if not taken():
    if 'see @zq1x' not in screen():
        fail('the draft is gone')
    until(lambda: '❯ d000/zq1x_longer_name.txt' in screen(), 'the row')
    tmux('send-keys', 'Enter')
until(lambda: 'see @d000/zq1x_longer_name.txt' in screen(), 'the pick stands in the prompt')
if REQUESTS:
    fail('the pick sent the prompt')
print('ok   Enter during the first walk sends nothing')

tmux('send-keys', 'Enter')
until(lambda: REQUESTS, 'the prompt goes')
if 'zq1x OLD' not in REQUESTS[0]:
    fail('the picked file did not go with it')
until(lambda: 'esc esc rewind' in screen(), 'the turn ended')

# The call that read the file makes the names old: the next list walks again.
put(f'{KB}/zq2x.b', 'zq2x NEW\n')
tmux('send-keys', '-l', 'and @zq2x')
until(lambda: 'zq2x.b' in screen(), 'the better file is found')
time.sleep(0.5)
rows = screen().splitlines()
new = next((at for at, row in enumerate(rows) if row.strip().endswith('zq2x.b')), None)
old = next((at for at, row in enumerate(rows) if 'd000/zq2x_longer_name.txt' in row), None)
if new is None or old is None or new > old:
    fail('the better file does not stand first')
if not rows[old].startswith('❯') or rows[new].startswith('❯'):
    fail('a file that came late took the focus')
tmux('send-keys', 'Enter')
until(lambda: 'and @d000/zq2x_longer_name.txt' in screen(), 'Enter takes the row that was in focus')
print('ok   a file found late takes no focus')

# A key moves the focus as before, and another letter begins at the top.
tmux('send-keys', '-l', 'or @zq2')
time.sleep(0.6)
if '❯ zq2x.b' not in screen():
    fail('a new word does not begin at the first row')
tmux('send-keys', 'Down')
until(lambda: '❯ d000/zq2x_longer_name.txt' in screen(), 'Down moves the focus')
tmux('send-keys', '-l', 'x')
until(lambda: '❯ zq2x.b' in screen(), 'a letter puts it back')
tmux('send-keys', 'Enter')
until(lambda: 'or @zq2x.b' in screen(), 'Enter takes the first row')
if len(REQUESTS) != 1:
    fail('a pick sent the prompt')
own_home.kill_server(SOCK)
print('late rows: all ok')
