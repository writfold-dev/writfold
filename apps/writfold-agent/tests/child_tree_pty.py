#!/usr/bin/env python3
"""A child with a tree of its own, the way people have it: it edits a file,
makes one, runs a command that writes, commits, and is adopted. Once with the
KB a repository of its own in the home folder, once with it a folder of the
project. The command also tries what it must not write.

Usage: child_tree_pty.py WRITFOLD-AGENT WRITFOLD
"""
import glob
import http.server
import json
import os
import shutil
import subprocess
import sys
import threading
import time

sys.dont_write_bytecode = True
import own_home

os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = own_home.binary(1)
WRITFOLD = own_home.binary(2)
FIXTURES = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                        '..', 'src', 'provider', 'fixtures')
ROOT = own_home.folder()
SOCK = os.path.join(ROOT, 's.sock')
READ = open(os.path.join(FIXTURES, 'call.sse')).read()
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
TOOLS = ('read', 'edit', 'commit', 'run', 'spawn')
SCRIPT = {}
REQUESTS = []


def calls(tool, args):
    """The recorded call, asking for `tool` with `args` in place of its read."""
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
        done = body.count('"function_call_output"')
        role = next((r for r in ('PARENT-ASK', 'CHILD-ASK', 'IDLE-ASK') if r in body), None)
        steps = SCRIPT.get(role, [])
        stream = steps[done] if done < len(steps) else TEXT
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(stream)))
        self.end_headers()
        self.wfile.write(stream)

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)


def git(where, *args):
    return subprocess.check_output(('git', *args), cwd=where, text=True,
                                   stderr=subprocess.STDOUT)


def repository(where):
    os.makedirs(where, exist_ok=True)
    git(where, 'init', '-q', '-b', 'main')
    git(where, 'config', 'user.name', 't')
    git(where, 'config', 'user.email', 't@example.invalid')


def committed(where, what):
    git(where, 'add', '-A')
    git(where, 'commit', '-qm', what)


def world(place):
    """A project and its KB, `apart` in the home folder or `within` it."""
    project = os.path.join(ROOT, place)
    repository(project)
    put(f'{project}/notes.txt', 'base\n')
    committed(project, 'notes')
    kb = os.path.join(ROOT, 'made-' + place)
    repository(kb)
    put(f'{kb}/inventory/assets/.gitkeep', '')
    committed(kb, 'f')
    out = subprocess.check_output(
        [WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo',
         '--task', 'review', '--note', 'start'], cwd=kb, text=True)
    run = next(word for word in out.split() if word.startswith('run-'))
    for tool in TOOLS:
        put(f'{kb}/.writfold/tools/{tool}.toml',
            f'schema = "writfold-tool/1"\nid = "{tool}"\ndescription = "{tool}."\n')
    put(f'{kb}/.writfold/agents/maker.toml',
        'schema = "writfold-agent-profile/2"\nid = "maker"\ndescription = "Makes."\n'
        f'tools = {json.dumps(list(TOOLS))}\ninstructions = "Work."\n')
    put(f'{kb}/.writfold/plans/look.toml',
        'schema = "writfold-plan/1"\nname = "look"\nsteps = [\n  "review: deliver:pr-comment",\n]\n')
    subprocess.check_output([WRITFOLD, 'kb', 'plan', 'use', 'look', '--run', run], cwd=kb)
    if place == 'apart':
        committed(kb, 'profiles')
        home = os.path.join(os.environ['HOME'], 'kb')
        shutil.move(kb, home)
        return project, home, run
    shutil.rmtree(f'{kb}/.git')
    shutil.move(kb, f'{project}/kb')
    committed(project, 'kb')
    return project, f'{project}/kb', run


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def shown():
    return tmux('capture-pane', '-p', '-J', '-S', '-200')


def fail(what):
    print('FAIL:', what)
    print(outputs())
    print(shown())
    own_home.kill_server(SOCK)
    sys.exit(1)


def outputs():
    """What the tools said, in order, each once."""
    seen = []
    for body in REQUESTS:
        for item in json.loads(body).get('input', []):
            if item.get('type') == 'function_call_output' and item['output'] not in seen:
                seen.append(item['output'])
    return '\n'.join(seen)


def play(project, kb, run, session, script):
    SCRIPT.clear()
    SCRIPT.update(script)
    REQUESTS.clear()
    own_home.kill_server(SOCK)
    tmux('new-session', '-d', '-x', '200', '-y', '50', '-c', project, 'sh', '-c',
         f'OPENAI_API_KEY=sk-test-PTY OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
         f'"{AGENT}" --kb "{kb}" --run {run} --session {session} --model openai; '
         'echo "exit=$?"; sleep 120')
    for _ in range(120):
        time.sleep(0.25)
        if 'shift+tab' in shown():
            break
    tmux('send-keys', '-l', 'PARENT-ASK')
    time.sleep(0.3)
    tmux('send-keys', 'Enter')
    want = len(script['PARENT-ASK'])
    for _ in range(240):
        time.sleep(0.5)
        if any('PARENT-ASK' in body and body.count('"function_call_output"') >= want
               for body in REQUESTS):
            break
        screen = shown()
        # A box takes keys only once the keyboard has been quiet.
        if 'keys go to the box' in screen or (
                '1  Yes' in screen and 'keys go to the prompt' not in screen):
            tmux('send-keys', '1')
            time.sleep(2)
    else:
        fail('the parent never ended')
    time.sleep(1)
    print(f'-- {session}')
    tmux('send-keys', 'C-c')
    tmux('send-keys', 'C-c')
    time.sleep(1)


def spawn(prompt):
    if prompt == 'IDLE-ASK':
        return calls('spawn', {'name': 'idle', 'prompt': prompt, 'tree': 'own'})
    return calls('spawn', {'profile': 'maker', 'prompt': prompt, 'tree': 'own',
                           'askable': ['commit']})


for place in ('apart', 'within'):
    project, kb, run = world(place)
    session = f's-{place}'
    trees = f'{project}/.git/writfold/child-trees'
    # What a command in the second child's tree must leave alone: the other
    # child's tree, the repository, its own `.git` file, the KB.
    refused = [f'{trees}/{session}-1/escaped', f'{project}/.git/config',
               f'{project}/.git/escaped', '.git', f'{kb}/escaped']
    command = ('echo ran > ran; for at in ' + ' '.join(refused) +
               '; do (echo "#" >> $at) 2>/dev/null && echo "WROTE $at"; done; echo tried')
    play(project, kb, run, session, {
        'PARENT-ASK': [spawn('IDLE-ASK'), spawn('CHILD-ASK'),
                       calls('adopt', {'agent': 'main/maker'})],
        'CHILD-ASK': [calls('read', {'path': 'notes.txt'}),
                      calls('edit', {'path': 'notes.txt', 'before': 'base', 'after': 'edited'}),
                      calls('edit', {'path': 'made', 'create': 'made\n'}),
                      calls('run', {'command': command, 'write': True}),
                      calls('commit', {'message': 'work', 'paths': ['notes.txt', 'made', 'ran']})],
    })
    said = outputs()
    for word in ('tried', 'adopted main/maker: 3 path(s)'):
        if word not in said:
            fail(f'{place}: nothing said {word!r}')
    if any(line.startswith('WROTE ') for line in said.splitlines()):
        fail(f'{place}: the command wrote outside its tree')
    for path, text in (('notes.txt', 'edited\n'), ('made', 'made\n'), ('ran', 'ran\n')):
        at = f'{project}/{path}'
        if not os.path.isfile(at) or open(at).read() != text:
            fail(f'{place}: {path} did not come to the project')
    if glob.glob(f'{kb}/.git/writfold/child-trees/*') and place == 'apart':
        fail('a tree was made in the KB')
    if git(project, 'status', '--porcelain', '--untracked-files=all').count('escaped'):
        fail(f'{place}: a refused file is in the project')
    print('ok', place)

# No repository: an own tree is refused, and the refusal says why.
_, kb, run = world('apart') if not os.path.exists(f'{os.environ["HOME"]}/kb') else (
    None, f'{os.environ["HOME"]}/kb', None)
bare = os.path.join(ROOT, 'plain')
os.makedirs(bare)
out = subprocess.check_output(
    [WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo', '--task', 'review',
     '--note', 'again'], cwd=kb, text=True)
run = next(word for word in out.split() if word.startswith('run-'))
play(bare, kb, run, 's-none', {'PARENT-ASK': [spawn('IDLE-ASK')]})
if 'needs the work tree to be in a Git repository' not in outputs():
    fail('no repository: the refusal does not say why')
print('ok no repository')
own_home.kill_server(SOCK)
server.shutdown()
