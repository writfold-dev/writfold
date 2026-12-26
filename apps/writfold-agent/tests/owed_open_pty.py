"""What is owed is never let through unasked (#1692).

A rule that denies for something owed refuses the same call twice and then
puts it to the operator. In open, which asks nobody, it stays a refusal; in
auto a box opens on No; with no operator it is refused. The real binary, the
real policy and the real engine, against a provider on this machine.

    python3 owed_open_pty.py path/to/writfold-agent path/to/writfold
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
WRITFOLD = own_home.binary(2)
FIXTURES = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                        '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = own_home.folder()
SOCK = os.path.join(ROOT, 's.sock')
READ = open(os.path.join(FIXTURES, 'call.sse')).read()
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
TIMES = 4
BOX = 'run this call, once'
READ_A = ('read', {'path': 'src/config.rs'})
PUSH = ('run', {'command': 'git push origin HEAD'})
NEVER = ('read', {'path': 'secret/x.txt'})
GUIDE = ('read', {'path': 'docs/guide.md'})
# What the model asks for, in order; `None` is an answer with no call.
STEPS = []
REQUESTS = []
FAILED = []


def check(name, ok, detail=''):
    print(('ok   ' if ok else 'FAIL ') + name)
    if not ok:
        FAILED.append(name)
        print(str(detail)[-1500:])


def calls(tool, args):
    rows = []
    for event in READ.split('\n\n'):
        head, _, data = event.partition('data: ')
        if not data or 'function_call_arguments.delta' in event:
            continue
        data = json.loads(data)
        if 'arguments' in data:
            data['arguments'] = json.dumps(args)
        if data.get('item', {}).get('type') == 'function_call':
            data['item']['name'] = tool
            if data['item']['arguments']:
                data['item']['arguments'] = json.dumps(args)
        rows.append(f'{head}data: {json.dumps(data)}\n\n')
    return ''.join(rows).encode()


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get('Content-Length', '0'))).decode()
        REQUESTS.append(body)
        at = len(REQUESTS) - 1
        step = STEPS[at] if at < len(STEPS) else None
        stream = calls(*step) if step else TEXT
        try:
            self.send_response(200)
            self.send_header('Content-Type', 'text/event-stream')
            self.send_header('Content-Length', str(len(stream)))
            self.end_headers()
            self.wfile.write(stream)
        except OSError:
            pass

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)


def rule(kb, name, matches, require):
    put(f'{kb}/.writfold/guards/{name}.toml',
        f'schema = "writfold-guard-rule/1"\nid = "{name}"\nevent = "pre-tool-use"\n'
        f'{matches}\nrequire = ["{require}"]\naction = "deny"\n')


def world(name):
    kb = os.path.join(ROOT, name, 'kb')
    os.makedirs(os.path.join(kb, 'inventory/assets'))
    put(f'{kb}/inventory/assets/.gitkeep', '')
    put(f'{kb}/src/config.rs', 'pub const DEFAULT_MS: u64 = 5;\n')
    put(f'{kb}/docs/guide.md', '# Guide\n')
    put(f'{kb}/secret/x.txt', 'SECRET-WORD\n')
    rule(kb, 'guide-first', 'tools = ["read"]\npaths = ["src/**"]', 'saw:file.read:docs/guide.md')
    rule(kb, 'gate-first', 'commands = ["git push"]', 'gate:unit')
    rule(kb, 'no-secret', 'tools = ["read"]\npaths = ["secret/**"]', 'never')

    def git(*args):
        subprocess.check_output(['git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', *args], cwd=kb)

    git('init', '-q')
    git('add', '-A')
    git('commit', '-q', '-m', 'fixture')
    out = subprocess.check_output(
        [WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo', '--task', 'review',
         '--note', 'start'], cwd=kb, text=True)
    return kb, next(word for word in out.split() if word.startswith('run-'))


def environment(name):
    home = os.path.join(ROOT, name, 'home')
    os.makedirs(home, exist_ok=True)
    return [f'HOME={home}', f'OPENAI_API_KEY={KEY}', f'OPENAI_BASE_URL={BASE}',
            f'XDG_STATE_HOME={ROOT}/{name}/state']


def outputs():
    """Every call's answer, as the model was given it, in order."""
    seen = {}
    for body in REQUESTS:
        for number, item in enumerate(json.loads(body)['input']):
            if item.get('type') == 'function_call_output':
                seen[(body.count('CHILD go') > 0, number)] = str(item['output'])
    return list(seen.values())


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-J', '-S', '-500')


def until(test, seconds=30):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if test():
            return True
        time.sleep(0.2)
    return test()


def session(name, flags, steps):
    """A session at a terminal whose model asks for `steps`."""
    kb, run = world(name)
    STEPS[:] = steps
    REQUESTS.clear()
    command = ' '.join(environment(name)) + (
        f' "{AGENT}" --kb "{kb}" --run {run} --session s-{name} --model openai {flags}; sleep 60')
    tmux('new-session', '-d', '-s', name, '-x', '110', '-y', '40', '-c', kb, 'sh', '-c', command)
    check(f'{name}: the session opens', until(lambda: ('OPEN' if flags else 'auto') in screen()), screen())
    time.sleep(1.5)
    tmux('send-keys', '-t', name, '-l', 'go')
    time.sleep(0.3)
    tmux('send-keys', '-t', name, 'Enter')


def nothing_passed(where, answers):
    given = '\n'.join(answers)
    check(f'{where}: the file behind the rule was never read', 'DEFAULT_MS' not in given, given)
    check(f'{where}: the never rule let nothing through', 'SECRET-WORD' not in given, given)


# Open: every repeat stays a refusal, for a read, a push and a `never`; then
# what was owed is paid and the read passes.
steps = [READ_A] * TIMES + [PUSH] * TIMES + [NEVER] * TIMES + [None]
session('open', '--open', steps)
check('open: every call is answered and the turn ends',
      until(lambda: len(REQUESTS) == len(steps), 90), screen())
answers = outputs()
check('open: each call has its refusal', len(answers) == 3 * TIMES, answers)
check('open: the read says what is owed, also the fourth time',
      len(answers) >= TIMES and all('docs/guide.md' in a for a in answers[:TIMES]), answers[:TIMES])
check('open: the push says what is owed, also the fourth time',
      all('unit' in a for a in answers[TIMES:2 * TIMES]), answers[TIMES:2 * TIMES])
check('open: no box and no "let it through"',
      'let it through' not in screen() and BOX not in screen(), screen())
nothing_passed('open', answers)
tmux('kill-session', '-t', 'open')

session('paid', '--open', [READ_A, GUIDE, READ_A, None])
check('open: the turn ends', until(lambda: len(REQUESTS) == 4, 60), screen())
check('open: once what was owed is met the read passes', 'DEFAULT_MS' in (outputs() or [''])[-1], outputs())
tmux('kill-session', '-t', 'paid')

# Open, a child: the same refusal, each time.
steps = [('spawn', {'name': 'child', 'prompt': 'CHILD go'})] + [READ_A] * TIMES + [None, None]
session('child', '--open', steps)
check('child: the child ends and then the parent',
      until(lambda: len(REQUESTS) == len(steps), 90), screen())
check('child: each of its calls was refused',
      sum(a.count('docs/guide.md') > 0 for a in outputs()) >= TIMES, outputs())
nothing_passed('child', outputs())
tmux('kill-session', '-t', 'child')

# Auto: as before, a box after the second refusal, and it opens on No.
session('auto', '', [READ_A] * 3 + [None])
check('auto: the third is put to the operator', until(lambda: BOX in screen(), 60), screen())
check('auto: two were refused before the box', len(REQUESTS) == 3, len(REQUESTS))
time.sleep(1.5)
tmux('send-keys', '-t', 'auto', 'Enter')
check('auto: enter answers No', until(lambda: len(REQUESTS) == 4, 60), screen())
nothing_passed('auto', outputs())
tmux('kill-session', '-t', 'auto')

# No operator: open cannot start there, and in auto the question has nobody
# to go to, so each repeat is refused.
for name, steps in [('headless', [READ_A] * TIMES + [PUSH] * TIMES + [None])]:
    kb, run = world(name)
    STEPS[:] = steps
    REQUESTS.clear()
    ran = subprocess.run(
        ['env', *environment(name), AGENT, '--kb', kb, '--run', run, '--session', f's-{name}',
         '--model', 'openai', '--prompt', 'go'], cwd=kb, capture_output=True, text=True, timeout=120)
    check('headless: every call is answered', len(REQUESTS) == len(steps), ran.stdout + ran.stderr)
    nothing_passed('headless', outputs())
    check('headless: every call was refused', len(outputs()) == 2 * TIMES
          and all(a.startswith('refused') for a in outputs()), outputs())

own_home.kill_server(SOCK)
server.shutdown()
sys.exit(1 if FAILED else 0)
