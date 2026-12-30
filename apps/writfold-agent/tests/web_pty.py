"""The web from a terminal (#1339), through tmux.

    python3 web_pty.py path/to/writfold-agent path/to/writfold

The case that was refused: the operator's file lists no web origin and the
model calls `web`. A box asks, with the whole URL; a yes that keeps the site
fetches the page, writes the origin into the operator's harness.toml with
their comment as it was, and the next page of it is not asked about. The
page and the model are one server on this machine: nothing else is reached.
Exits 1 on the first failure.
"""
import http.server
import json
import os
import subprocess
import sys
import threading
import time

import own_home

# These look at the shell's scrollback; the full screen is full_pty.py's.
os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = own_home.binary(1)
WRITFOLD = own_home.binary(2)
ROOT = own_home.folder()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
FILE = f'{ROOT}/home/.config/writfold/harness.toml'
MINE = 'schema = "writfold-harness/1"\n# my own note\n'
STEPS = []
ASKED = []


def event(kind, **fields):
    return f'event: {kind}\ndata: {json.dumps(dict(type=kind, **fields))}\n\n'


def stream(path):
    """One response: a `web` call of `path`, or the closing text."""
    done = dict(id='resp', status='completed',
                usage=dict(input_tokens=200, output_tokens=40, total_tokens=240))
    out = event('response.created', response=dict(id='resp', status='in_progress'))
    if path is None:
        out += event('response.output_text.delta', output_index=0, delta='Done reading.')
    else:
        item = dict(type='function_call', id=f'fc_{len(ASKED)}', call_id=f'call_{len(ASKED)}',
                    name='web', arguments=json.dumps(dict(url=BASE + path)))
        out += event('response.output_item.done', output_index=0, item=item)
    return (out + event('response.completed', response=done)).encode()


class Handler(http.server.BaseHTTPRequestHandler):
    def reply(self, status, kind, body):
        self.send_response(status)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        ASKED.append(self.path)
        if self.path == '/robots.txt':
            self.reply(404, 'text/plain', b'')
        else:
            self.reply(200, 'text/plain', f'The limit of {self.path} is 40.\n'.encode())

    def do_POST(self):
        self.rfile.read(int(self.headers.get('Content-Length', '0')))
        self.reply(200, 'text/event-stream', stream(STEPS.pop(0) if STEPS else None))

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)


os.makedirs(KB)
subprocess.check_call(['git', 'init', '-q'], cwd=KB)
put(f'{KB}/inventory/assets/.gitkeep', '')
subprocess.check_call(['git', 'add', '-A'], cwd=KB)
subprocess.check_call(['git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid',
                       'commit', '-q', '-m', 'fixture'], cwd=KB)
out = subprocess.check_output([WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo',
                               '--task', 'web', '--note', 'start'], cwd=KB, text=True)
RUN = next(word for word in out.split() if word.startswith('run-'))
put(FILE, MINE)


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-S', '-200')


def expect(ok, what):
    if ok:
        print('ok  ', what)
        return
    print('FAIL:', what)
    print(screen())
    own_home.kill_server(SOCK)
    sys.exit(1)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if word in screen():
            return
    expect(False, f'shown: {word}')


def say(text):
    tmux('send-keys', '-l', text)
    tmux('send-keys', 'Enter')


tmux('new-session', '-d', '-x', '110', '-y', '50', '-c', KB, 'sh', '-c',
     f'HOME={ROOT}/home OPENAI_API_KEY=sk-test OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-web --model openai; sleep 120')
wait_for('gpt-6.3-astra')
STEPS.extend(['/limits', None])
say('Look up the limit.')
wait_for('Keep this site')
time.sleep(1.2)
box = screen()
expect(f'{BASE}/limits' in box, 'the box shows the whole URL')
said = ' '.join(box.replace('│', ' ').split())
for words in ('of a private network, is not on your list of web origins', 'leaves this machine',
              'the page is untrusted text', 'This site'):
    expect(words in said, f'the box says: {words}')
expect(ASKED == [], 'nothing was sent before the answer')
# The rows after Yes, No and Other: this site, then keeping it.
tmux('send-keys', '5')
tmux('send-keys', 'y')
tmux('send-keys', 'Enter')
wait_for('Done reading.')
expect('/limits' in ASKED, 'a yes fetches the page')
kept = open(FILE).read()
expect(kept == f'{MINE}\n[hold]\nscopes = ["web:{BASE}"]\n', f'the site is kept, the rest as it was: {kept!r}')
expect('is written into your harness.toml' in screen(), 'and the person is told')
STEPS.extend(['/other', None])
say('And the other page.')
for _ in range(60):
    if '/other' in ASKED:
        break
    time.sleep(0.25)
expect('/other' in ASKED, 'the next page of the site is fetched without a question')
# Open asks nothing: another address of this machine, on no list, is
# fetched because the call names it.
other = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=other.serve_forever, daemon=True).start()
say('/mode open')
wait_for('Open: no sandbox, nothing is asked')
time.sleep(1.2)
tmux('send-keys', '1')
tmux('send-keys', 'Enter')
time.sleep(1.0)
BASE = f'http://127.0.0.1:{other.server_address[1]}'
STEPS.extend(['/third', None])
say('And a third page.')
for _ in range(60):
    if '/third' in ASKED:
        break
    time.sleep(0.25)
expect('/third' in ASKED, 'open fetches an unlisted address of this machine without a question')
expect(open(FILE).read() == kept, 'and writes nothing')
own_home.kill_server(SOCK)
print('web_pty: all ok')
