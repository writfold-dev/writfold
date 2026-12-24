"""A model and an effort for a child (#975), against a server on this machine.

    python3 child_model.py path/to/writfold-agent path/to/writfold

The operator allows `small-model` for children. One run spawns a child that
names it and one that names a model nobody allowed; another spawns two
profiles, one naming each. The requests that reach the provider name the
chosen model and the parent's stay on its own; the refused child sends none;
the main agent's next request has each spawn's words. Exits 1 on the first
failure.
"""

import atexit
import http.server
import json
import os
import shlex
import subprocess
import sys
import threading
import time

import own_home

AGENT = own_home.binary(1)
WRITFOLD = own_home.binary(2)
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-CHILD-SENTINEL-0123456789'
ROOT = own_home.folder()
KB = os.path.join(ROOT, 'kb')
HOME = os.path.join(ROOT, 'home')
SPAWNS = open(os.path.join(FIXTURES, 'two_spawns.sse'), 'r').read()
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'r').read()
PROMPT = 'split the work between two'
REQUESTS = []
ARGS = []


def no_server():
    """A run that fails leaves no tmux server, or the agent in it, behind."""
    subprocess.run(['tmux', '-S', os.path.join(ROOT, 'tmux.sock'), 'kill-server'],
                   capture_output=True, check=False)


atexit.register(no_server)


def spawns():
    """The recorded two spawns, with this run's arguments."""
    stream = SPAWNS
    for name, args in zip(('alpha', 'beta'), ARGS):
        was = json.dumps({'name': name, 'prompt': f'task-{name}: say what you found'},
                         separators=(',', ':'))
        now = json.dumps(args, separators=(',', ':'))
        stream = stream.replace(json.dumps(was)[1:-1], json.dumps(now)[1:-1])
    return stream


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get('Content-Length', '0'))))
        text = json.dumps(body)
        main = PROMPT in text
        REQUESTS.append(('main' if main else 'child', body))
        stream = spawns() if main and 'function_call_output' not in text else TEXT
        data = stream.encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)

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


def profile(name, model):
    put(f'{KB}/.writfold/agents/{name}.toml',
        f'schema = "writfold-agent-profile/2"\nid = "{name}"\ndescription = "Looks."\n'
        f'skills = []\ntools = []\nmodel = "{model}"\neffort = "low"\n'
        f'instructions = "You look."\n')


SOCK = os.path.join(ROOT, 'tmux.sock')
os.makedirs(KB)
run('git', 'init', '-q', '-b', 'fix/limit')
put(f'{KB}/inventory/assets/.gitkeep', '')
profile('scout', 'small-model')
profile('dear', 'huge-model')
put(f'{KB}/.writfold/plans/look.toml',
    'schema = "writfold-plan/1"\nname = "look"\nsteps = [\n  "review: deliver:pr-comment",\n]\n')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
started = run(WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo', '--task', 'review',
    '--note', 'start')
RUN = next(word for word in started.split() if word.startswith('run-'))
run(WRITFOLD, 'kb', 'plan', 'use', 'look', '--run', RUN)
put(f'{HOME}/.config/writfold/harness.toml',
    'schema = "writfold-harness/1"\n[model]\nchildren = [\n'
    '  { id = "small-model", efforts = ["low"], note = "fast, for searches" },\n]\n')


def fail(what, out=''):
    print('FAIL:', what)
    print(out)
    for who, body in REQUESTS:
        print(who, body.get('model'), body.get('reasoning'))
    sys.exit(1)


def named(who):
    return sorted((body['model'], (body.get('reasoning') or {}).get('effort') or '')
                  for kind, body in REQUESTS if kind == who)


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True,
                                   timeout=20)


def screen():
    return tmux('capture-pane', '-p', '-t', 'u')


def wait_for(words):
    for _ in range(300):
        shown = screen()
        if words in shown:
            return shown
        time.sleep(0.2)
    fail(f'never showed: {words}', shown)


def key(*keys):
    tmux('send-keys', '-t', 'u', *keys)


def terminal(home, name, *more):
    command = ['env', '-i', f'PATH={os.environ["PATH"]}', 'TERM=xterm-256color', f'HOME={home}',
               f'XDG_STATE_HOME={ROOT}/state', f'OPENAI_API_KEY={KEY}', f'OPENAI_BASE_URL={BASE}',
               AGENT, '--kb', KB, '--session', name, *more]
    tmux('new-session', '-d', '-s', 'u', '-x', '120', '-y', '200', '-c', KB, shlex.join(command))


# One prompt in a person's terminal: a program's `--prompt` starts no child.
def session(args, name):
    REQUESTS.clear()
    ARGS[:] = args
    terminal(HOME, name, '--model-id', 'big-model')
    wait_for('big-model')
    key('-l', PROMPT)
    key('Enter')
    out = wait_for('Café is open.')
    for _ in range(150):
        if len([who for who, _ in REQUESTS if who == 'main']) == 2:
            break
        time.sleep(0.2)
    tmux('kill-server')
    time.sleep(0.5)
    if KEY in out:
        fail('the key was printed')
    told = json.dumps([body for who, body in REQUESTS if who == 'main'][-1])
    return out, told


def spawn(name, **more):
    return dict(name=name, prompt=f'task-{name}: say what you found', **more)


out, told = session([spawn('alpha', model='small-model', effort='low'),
                     spawn('beta', model='huge-model')], 'named')
if named('child') != [('small-model', 'low')]:
    fail('the allowed child, and it alone, asks on its model', out)
if named('main') != [('big-model', '')] * 2:
    fail('the parent kept its own model', out)
first = json.dumps(REQUESTS[0][1])
if 'small-model (efforts low): fast, for searches' not in first:
    fail('the model was not told what a child may run on', out)
for words in ('model=small-model effort=low source=spawn',
              'refused at subagent-start: the model huge-model is not one you may give a child',
              'allowed: big-model'):
    if words not in told:
        fail(f'the parent was not told: {words}', told)
print('ok   a spawn names an allowed model; another is refused and costs no request')


def profiled(name, prompt):
    return dict(profile=name, prompt=prompt)


out, told = session([profiled('scout', 'task-alpha: say what you found'),
                     profiled('dear', 'task-beta: say what you found')], 'profiled')
if named('child') != [('big-model', ''), ('small-model', 'low')]:
    fail('a profile runs on its model only where it is allowed', out)
for words in ('model=small-model effort=low source=profile',
              'profile asked for huge-model, which you do not allow for children; running on big-model'):
    if words not in told:
        fail(f'the parent was not told: {words}', told)
print('ok   a profile\'s model is used where allowed, and said where not')


# Read from the journal, with another model asked for now: each child is on
# the model it ran on.
env = dict(os.environ, HOME=HOME, OPENAI_API_KEY=KEY, OPENAI_BASE_URL=BASE,
           XDG_STATE_HOME=f'{ROOT}/state')
usage = subprocess.run([AGENT, '--kb', KB, '--model-id', 'later-model', '--session', 'named',
                        '--prompt', '/usage'], cwd=KB, env=env, text=True, capture_output=True,
                       timeout=120).stdout
# Whatever the columns' widths are (#1130).
rows = [' '.join(line.split()) for line in usage.splitlines()]
for words in ('alpha small-model·low', 'main big-model', 'on small-model', 'on big-model'):
    if not any(words in row for row in rows):
        fail(f'/usage of the resumed session does not say: {words}', usage)
print('ok   the journal replays each child on the model it ran on, and /usage counts by model')


# Allowing a model from the list (#1010), in a terminal: a home with no file,
# the key asks, the second press writes, and a spawn names the model.
FRESH = os.path.join(ROOT, 'fresh')
FILE = f'{FRESH}/.config/writfold/harness.toml'
os.makedirs(FRESH)


def open_session(*more):
    terminal(FRESH, 'allowed', '--model-id', 'big-model', *more)
    wait_for('big-model')


def list_models():
    key('-l', '/model ')
    wait_for('ctrl+s subagents')


# Down the list until the cursor is on `model`.
def move_to(model):
    for _ in range(40):
        if any(f'❯ {model}' in line for line in screen().splitlines()):
            return
        key('Down')
        time.sleep(0.2)
    fail(f'the list has no {model}', screen())


REQUESTS.clear()
ARGS[:] = [spawn('alpha', model='gpt-6.2-sol'), spawn('beta', model='gpt-6.2-sol')]
open_session()
list_models()
wait_for('subagents use the session\'s model')
move_to('gpt-6.2-sol')
key('C-s')
wait_for('A subagent may then be started on gpt-6.2-sol')
if os.path.exists(FILE):
    fail('the file was written before the question was answered')
key('C-s')
wait_for('subagents\n')
if open(FILE).read() != ('schema = "writfold-harness/1"\n[model]\nchildren = [\n'
                         '  { id = "gpt-6.2-sol" },\n]\n'):
    fail('the file it wrote', open(FILE).read())
key('C-s')
wait_for('subagents use the session\'s model')
if 'gpt-6.2-sol' in open(FILE).read():
    fail('disallowing left the model in the file', open(FILE).read())
key('C-s')
wait_for('subagents\n')
if REQUESTS:
    fail('the list asked the model something')
key('Escape')
time.sleep(0.5)
key('C-c')  # clears what is typed
time.sleep(0.5)
key('-l', PROMPT)
key('Enter')
for _ in range(150):
    if len(named('child')) == 2 and len(named('main')) == 2:
        break
    time.sleep(0.2)
if named('child') != [('gpt-6.2-sol', '')] * 2:
    fail('the children did not ask on the model just allowed', screen())
told = json.dumps(REQUESTS[0][1])
if 'MODELS A CHILD MAY RUN ON' not in told or '- gpt-6.2-sol (efforts' not in told:
    fail('the model was not told what a child may now run on', told)
tmux('kill-session', '-t', 'u')
time.sleep(0.5)
open_session()
list_models()
move_to('gpt-6.2-sol')
if not any('gpt-6.2-sol' in line and line.rstrip().endswith('subagents')
           for line in screen().splitlines()):
    fail('the resumed session does not mark the model', screen())
tmux('kill-server')
print('ok   a model is allowed from the list, asked about first, and children run on it')
