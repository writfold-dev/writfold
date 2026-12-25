"""Code in colour, from a real terminal (#1457), through tmux.

    python3 colour_pty.py path/to/writfold-agent path/to/writfold

A model on this machine asks to edit a Rust file and then answers with a
fenced block. The box that asks, the edit's rows and the block are coloured;
with NO_COLOR, and in sixteen colours, the same session shows the same text,
and sixteen colours leave a diff its own red and green. Exits 1 on the first
failure.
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

# The rows written to the scrollback are what cannot be coloured later.
os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = own_home.binary(1)
WRITFOLD = own_home.binary(2)
ROOT = own_home.folder()
SOCK = os.path.join(ROOT, 's.sock')
FILE = 'src/config.rs'
BEFORE = '/*\n a long comment\n let inside = 1;\n*/\nfn wait() -> u64 {\n    50\n}\n'
FENCE = 'Like this:\n\n```python\ndef wait():\n    return "soon"  # then\n```\n'
EDIT = dict(path=FILE, before=' let inside = 1;\n*/\nfn wait() -> u64 {\n    50',
            after=' let inside = 2;\n*/\nfn wait() -> u64 {\n    let ms = 250;\n    ms')
STEPS = []

KEYWORD = '38;2;249;38;114'
ON_FILL = '38;2;165;159;133'
STRING = '38;2;230;219;116'


def event(kind, **fields):
    return f'event: {kind}\ndata: {json.dumps(dict(type=kind, **fields))}\n\n'


def stream(step):
    """One response: a call of `edit` or `read`, or a text."""
    done = dict(id='resp', status='completed',
                usage=dict(input_tokens=200, output_tokens=40, total_tokens=240))
    out = event('response.created', response=dict(id='resp', status='in_progress'))
    if isinstance(step, str):
        out += event('response.output_text.delta', output_index=0, delta=step)
    else:
        name = 'edit' if 'before' in step else 'read'
        item = dict(type='function_call', id=f'fc_{name}', call_id=f'call_{name}', name=name,
                    arguments=json.dumps(step))
        out += event('response.output_item.done', output_index=0, item=item)
    return (out + event('response.completed', response=done)).encode()


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        self.rfile.read(int(self.headers.get('Content-Length', '0')))
        body = stream(STEPS.pop(0) if STEPS else 'Nothing more.')
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)


def fixture(kb):
    os.makedirs(kb)
    subprocess.check_call(['git', 'init', '-q'], cwd=kb)
    put(f'{kb}/inventory/assets/.gitkeep', '')
    put(f'{kb}/{FILE}', BEFORE)
    subprocess.check_call(['git', 'add', '-A'], cwd=kb)
    subprocess.check_call(['git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid',
                           'commit', '-q', '-m', 'fixture'], cwd=kb)
    out = subprocess.check_output([WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo',
                                   '--task', 'colour', '--note', 'start'], cwd=kb, text=True)
    return next(word for word in out.split() if word.startswith('run-'))


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


LAST = ['']


def screen(*escapes):
    LAST[0] = tmux('capture-pane', '-p', '-S', '-200', *escapes)
    return LAST[0]


def expect(ok, what):
    if ok:
        print('ok  ', what)
        return
    print('FAIL:', what)
    print(LAST[0])
    own_home.kill_server(SOCK)
    sys.exit(1)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if word in screen():
            return
    expect(False, f'shown: {word}')


def row(shown, words):
    """The first row that holds `words` once its sequences are taken out."""
    for line in shown.splitlines():
        if words in re.sub('\x1b\\[[0-9;]*[a-zA-Z]', '', line):
            return line
    return ''


def session(name, extra):
    """The edit and the block, in a new project; what was shown, coloured."""
    kb = os.path.join(ROOT, name)
    run = fixture(kb)
    tmux('new-session', '-d', '-x', '110', '-y', '50', '-c', kb, 'sh', '-c',
         f'HOME={ROOT}/home OPENAI_API_KEY=sk-test OPENAI_BASE_URL={BASE} {extra} '
         f'XDG_STATE_HOME={ROOT}/state-{name} '
         f'"{AGENT}" --kb "{kb}" --run {run} --session s-{name} --model openai; sleep 120')
    wait_for('gpt-6.3-astra')
    STEPS[:] = [dict(path=FILE), EDIT, FENCE]
    tmux('send-keys', '-l', '/mode confirm')
    tmux('send-keys', 'Enter')
    time.sleep(1.0)
    tmux('send-keys', '-l', 'Raise the wait.')
    tmux('send-keys', 'Enter')
    wait_for('wants to')
    time.sleep(1.2)
    box = screen('-e')
    tmux('send-keys', 'y')
    tmux('send-keys', 'Enter')
    wait_for('then')
    time.sleep(1.0)
    done = screen('-e')
    own_home.kill_server(SOCK)
    return box, done


def bare(shown):
    """The rows of the edit and the block, without sequences."""
    rows = [re.sub('\x1b\\[[0-9;]*[a-zA-Z]', '', line).rstrip() for line in shown.splitlines()]
    return [line for line in rows if re.search('^\\s+\\d+ [-+] |^\\s*[│┆] ', line)]


box, done = session('full', 'COLORTERM=truecolor')
expect(KEYWORD in row(box, '+     let ms = 250;'), 'the box colours the change')
expect(ON_FILL in row(box, 'let inside = 2;'), 'and knows it stands inside a comment')
expect(KEYWORD in row(done, '+     let ms = 250;'), 'the edit\'s rows are coloured')
expect(ON_FILL in row(done, '4 + */'), 'from the whole file: the end of a comment is one')
expect(KEYWORD in row(done, 'def wait():') and STRING in row(done, 'return "soon"'),
       'the fenced block is coloured')
_, plain = session('none', 'NO_COLOR=1')
expect('38;2;' not in plain, 'NO_COLOR writes no colour')
expect(bare(plain) == bare(done) and len(bare(done)) >= 5,
       f'the same text with and without: {bare(plain)} {bare(done)}')
_, few = session('few', 'COLORTERM= TERM=xterm')
expect('38;2;' not in few and '38;5;' not in few, 'sixteen colours write no other')
codes = re.compile('\x1b\\[([0-9;]*)m')
expect(any('35' in code.split(';') for code in codes.findall(row(few, 'def wait():'))),
       'and colour the fenced block')
expect(not any(part in ('32', '33', '35', '36', '93', '95')
               for code in codes.findall(row(few, 'let ms = 250;'))[1:]
               for part in code.split(';')),
       f'and no code on a diff\'s row: {row(few, "let ms = 250;")!r}')
expect(bare(few) == bare(done), 'with the same text')
print('colour_pty: all ok')
