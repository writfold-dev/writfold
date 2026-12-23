"""A model and an effort for a child (#975), against a server on this machine.

    python3 child_model.py path/to/writfold-agent path/to/writfold

The operator allows `small-model` for children. One run spawns a child that
names it and one that names a model nobody allowed; another spawns two
profiles, one naming each. The requests that reach the provider name the
chosen model and the parent's stay on its own; the refused child sends none;
the main agent's next request has each spawn's words. Exits 1 on the first
failure.
"""

import http.server
import json
import os
import subprocess
import sys
import tempfile
import threading

AGENT = os.path.abspath(sys.argv[1])
WRITFOLD = os.path.abspath(sys.argv[2])
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-CHILD-SENTINEL-0123456789'
ROOT = tempfile.mkdtemp()
KB = os.path.join(ROOT, 'kb')
HOME = os.path.join(ROOT, 'home')
SPAWNS = open(os.path.join(FIXTURES, 'two_spawns.sse'), 'r').read()
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'r').read()
PROMPT = 'split the work between two'
REQUESTS = []
ARGS = []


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


def session(args, name):
    REQUESTS.clear()
    ARGS[:] = args
    env = dict(os.environ, HOME=HOME, OPENAI_API_KEY=KEY, OPENAI_BASE_URL=BASE,
               XDG_STATE_HOME=f'{ROOT}/state')
    done = subprocess.run([AGENT, '--kb', KB, '--model-id', 'big-model', '--session', name, '--prompt', PROMPT],
                          cwd=KB, env=env, text=True, capture_output=True, timeout=120)
    out = done.stdout + done.stderr
    if done.returncode != 0:
        fail(f'exit {done.returncode}', out)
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
for words in ('alpha  small-model·low', 'main  big-model', 'on small-model', 'on big-model'):
    if words not in usage:
        fail(f'/usage of the resumed session does not say: {words}', usage)
print('ok   the journal replays each child on the model it ran on, and /usage counts by model')
