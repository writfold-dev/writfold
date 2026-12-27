"""One session with a child, a cut and a refused request (#1693): the
session's sum, the record's lines and the count of its journal agree.

    python3 sums_pty.py path/to/writfold-agent

Every answer of the server on this machine says 120 tokens in and 30 out.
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

os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = own_home.binary(1)
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = own_home.folder()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')


def stream(item):
    """A response of `item`: its words, or one call of `spawn`."""
    events = [{'type': 'response.created', 'response': {'id': 'r', 'status': 'in_progress'}}]
    if isinstance(item, str):
        events.append({'type': 'response.output_text.delta', 'item_id': 'm', 'output_index': 0,
                       'content_index': 0, 'delta': item})
    else:
        call = {'type': 'function_call', 'id': 'fc', 'call_id': 'c', 'name': 'spawn'}
        arguments = json.dumps(item)
        events += [
            {'type': 'response.output_item.added', 'output_index': 0,
             'item': dict(call, arguments='')},
            {'type': 'response.function_call_arguments.done', 'item_id': 'fc', 'output_index': 0,
             'arguments': arguments},
            {'type': 'response.output_item.done', 'output_index': 0,
             'item': dict(call, arguments=arguments)}]
    events.append({'type': 'response.completed', 'response': {
        'id': 'r', 'status': 'completed',
        'usage': {'input_tokens': 120, 'output_tokens': 30, 'total_tokens': 150}}})
    return ''.join(f'event: {e["type"]}\ndata: {json.dumps(e)}\n\n' for e in events)


LONG = 'word ' * 12000
# One answer to each request in turn; None refuses it.
ANSWERS = [{'name': 'look', 'prompt': 'Look.'}, 'seen.', LONG + 'first.', LONG + 'second.',
           'third.', 'THE SUMMARY.', 'fourth.', None]
REQUESTS = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        self.rfile.read(int(self.headers.get('Content-Length', '0')))
        REQUESTS.append(1)
        item = ANSWERS[len(REQUESTS) - 1] if len(REQUESTS) <= len(ANSWERS) else None
        body = b'' if item is None else stream(item).encode()
        self.send_response(400 if item is None else 200)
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


def run(*cmd, cwd=KB):
    return subprocess.check_output(cmd, cwd=cwd, text=True, stderr=subprocess.STDOUT)


os.makedirs(KB)
run('git', 'init', '-q', '-b', 'fix/limit')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/src/config.rs', 'pub const DEFAULT_MS: u64 = 5;\n')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-S', '-200').splitlines()


def fail(what):
    print('FAIL:', what)
    print('\n'.join(screen()))
    own_home.kill_server(SOCK)
    sys.exit(1)


def command(extra):
    return (f'HOME={ROOT}/home OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
            f'"{AGENT}" --kb "{KB}" {extra}')


def start(name, extra):
    tmux('new-session', '-d', '-s', name, '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
         command(extra) + '; echo "exit=$?"; sleep 120')


def pane(name):
    return tmux('capture-pane', '-p', '-S', '-200', '-t', name)


def until(name, word, tries=60):
    for _ in range(tries):
        if word in pane(name):
            return
        time.sleep(0.25)
    print(pane(name))
    fail(f'{name} never showed: {word}')


def line(name, words):
    tmux('send-keys', '-t', name, '-l', words)
    time.sleep(0.4)
    tmux('send-keys', '-t', name, 'Enter')


start('one', f'--session s-sums')
until('one', 'esc esc rewind')
for words, said in (('One.', 'first.'), ('Two.', 'second.'), ('Three.', 'third.')):
    line('one', words)
    until('one', said)
    time.sleep(0.8)
line('one', '/compact')
until('one', 'context cut · asked by you')
line('one', 'Four.')
until('one', 'fourth.')
time.sleep(0.8)
line('one', 'Five.')
until('one', '400')
time.sleep(1)
own_home.kill_server(SOCK)
if len(REQUESTS) != len(ANSWERS):
    fail(f'{len(REQUESTS)} requests, not {len(ANSWERS)}')

ENV = dict(os.environ, HOME=f'{ROOT}/home', OPENAI_API_KEY=KEY, OPENAI_BASE_URL=BASE,
           XDG_STATE_HOME=f'{ROOT}/state')


def said(*args):
    return subprocess.check_output([AGENT, *args], cwd=KB, env=ENV, text=True)


page = said('--kb', KB, '--session', 's-sums', '--prompt', '/usage')
lines = page.splitlines()
at = next((n for n, r in enumerate(lines) if r.strip().startswith('reported')), len(lines))
row = ' '.join(lines[at:at + 2]).split()
# Seven answered and one failed, 840 tokens in and 210 out.
if not all(cell in row for cell in ('7', '1', 'failed', '840', '210')):
    print(page)
    fail(f'the session sum: {row}')

record = []
for folder, _, names in os.walk(f'{ROOT}/state'):
    for name in names:
        for text in open(os.path.join(folder, name), errors='replace'):
            try:
                record.append(json.loads(text))
            except ValueError:
                pass
answered = [r for r in record if isinstance(r, dict) and 'in' in r]
sums = (len(answered), sum(r['in'] for r in answered), sum(r['out'] for r in answered))
if sums != (7, 840, 210):
    fail(f'the record says {sums}')

total = json.loads(said('sessions', 'count', '--json',
                        f'{KB}/.git/writfold/journal/session-s-sums.jsonl'))['total']
counted = tuple(total[key] for key in ('requests', 'summaries', 'tokens_in', 'tokens_out'))
if counted != (7, 1, 840, 210):
    fail(f'the count of the journal says {counted}')
print('sums: ok')
