"""A rule that denies still refuses in open, however often the call comes
(#1692), through tmux.

    python3 open_owed_pty.py path/to/writfold-agent path/to/writfold

Open asks nothing, and what a file turns off, a rule that denies and the
reserved places still refuse. A rule that denies for something owed (a file
not read, a gate not run) becomes a question to the operator once the same
call was refused twice; in open there is no question, so it stays a refusal.
Each scene sends the same call four times and looks at what it did, not at
what was said: the file is as it was, nothing was pushed, the command did not
run. A rule that changes in the middle of the session, to an `ask` or to
nothing, stops the session: the call is refused for the changed policy and
the model is asked nothing more. A stop that is owed is refused each time
and the turn ends with work owed, never settled. Each scene runs; exits 1
when one failed.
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
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = own_home.folder()
HOME = os.path.join(ROOT, 'home')
READ = open(os.path.join(FIXTURES, 'call.sse')).read()
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
TIMES = 4
# The scene that runs: the main agent's steps and its child's, what each was
# asked, and what to do before a request is answered.
NOW = {'main': [], 'child': [], 'asked': [], 'child_asked': [], 'before': {}}

RULE = ('schema = "writfold-guard-rule/1"\nid = "first"\nevent = "pre-tool-use"\n'
        '{match}\nrequire = ["{require}"]\naction = "{action}"\n')
STOP = ('schema = "writfold-guard-rule/1"\nid = "first"\nevent = "stop"\n'
        'require = ["saw:shell:writfold kb find"]\naction = "block"\nlimit = 2\n')
GATE = ('schema = "writfold-gate/1"\nid = "unit"\nversion = 1\nclass = "mechanical"\n'
        'argv = ["true"]\ntimeout_seconds = 30\nscope = ["src/config.rs"]\n')
EDIT = ('edit', {'path': 'src/config.rs', 'before': 'u64 = 5', 'after': 'u64 = 6'})
READS = ('read', {'path': 'src/config.rs'})
ECHO = ('run', {'command': 'echo it-ran'})
PUSH = ('run', {'command': 'git push origin HEAD:refs/heads/pushed'})
GUIDE_FIRST = 'saw:file.read:docs/guide.md'


def calls(tool, args):
    """The recorded call, asking for `tool` with `args` in place of its read."""
    rows = []
    for event in READ.split('\n\n'):
        if 'function_call_arguments.delta' in event:
            continue
        head, _, data = event.partition('data: ')
        if not data:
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
        child = json.loads(body)['model'] == 'huge'
        asked, steps = (NOW['child_asked'], NOW['child']) if child else (NOW['asked'], NOW['main'])
        at = len(asked)
        if not child and at in NOW['before']:
            NOW['before'][at]()
        asked.append(body)
        stream = calls(*steps[at]) if at < len(steps) else TEXT
        # A turn the loop never saw at work has no closing row.
        time.sleep(0.3)
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(stream)))
        self.end_headers()
        try:
            self.wfile.write(stream)
        except OSError:
            # The session this answer was for has ended.
            pass

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'
os.makedirs(HOME)


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)


def git(kb, *args):
    return subprocess.check_output(['git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', *args],
                                   cwd=kb, text=True, stderr=subprocess.STDOUT)


class Failed(Exception):
    """A scene's first failure ends that scene."""


FAILED = []


def tmux(sock, *args):
    return subprocess.check_output(['tmux', '-S', sock, '-f', '/dev/null', *args], text=True)


def world(name, rule):
    """A KB of its own with one rule, a remote beside it and a run."""
    kb = os.path.join(ROOT, name, 'kb')
    remote = os.path.join(ROOT, name, 'remote.git')
    os.makedirs(kb)
    subprocess.run(['git', 'init', '-q', '--bare', remote], check=True)
    git(kb, 'init', '-q')
    git(kb, 'remote', 'add', 'origin', remote)
    put(f'{kb}/inventory/assets/.gitkeep', '')
    put(f'{kb}/src/config.rs', 'pub const DEFAULT_MS: u64 = 5;\n')
    put(f'{kb}/docs/guide.md', '# Guide\n')
    put(f'{kb}/.writfold/gates/unit.toml', GATE)
    put(f'{kb}/.writfold/guards/first.toml', rule)
    git(kb, 'add', '-A')
    git(kb, 'commit', '-q', '-m', 'fixture')
    out = subprocess.check_output([WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo',
                                   '--task', 'review', '--note', 'start'], cwd=kb, text=True)
    return kb, remote, next(word for word in out.split() if word.startswith('run-'))


def session(name, kb, run, main, child=(), before=None, wait=None, then=None):
    """One session in open: the main agent's steps, each with its result (the
    first `wait` of them); `then` looks at the session before it ends."""
    sock = os.path.join(ROOT, name, 's.sock')
    NOW.update(main=list(main), child=list(child), asked=[], child_asked=[], before=before or {})

    def screen():
        return tmux(sock, 'capture-pane', '-p', '-S', '-500')

    def fail(what):
        print(f'FAIL: {what}')
        print('\n'.join(row for row in screen().splitlines() if row.strip())[-2500:])
        own_home.kill_server(sock)
        raise Failed(what)

    def results(asked, count, whose):
        got = []
        for at in range(count):
            for _ in range(160):
                if any(sign in screen() for sign in ('enter sends', '1  Yes', '2  No')):
                    fail(f'{whose}: a box was drawn in open')
                if len(asked) > at + 1:
                    items = json.loads(asked[at + 1])['input']
                    outputs = [str(item['output']) for item in items if item.get('type') == 'function_call_output']
                    got.append(outputs[-1])
                    break
                time.sleep(0.25)
            else:
                fail(f'{whose}: no result of call {at + 1}')
        return got

    tmux(sock, 'new-session', '-d', '-x', '110', '-y', '40', '-c', kb, 'sh', '-c',
         f'HOME={HOME} OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/{name}/state '
         f'"{AGENT}" --kb "{kb}" --run {run} --session s-{name} --model openai --open; '
         'echo "exit=$?"; sleep 120')
    for _ in range(80):
        if 'OPEN' in screen():
            break
        time.sleep(0.25)
    else:
        fail('the session did not start in open')
    time.sleep(1.5)
    tmux(sock, 'send-keys', '-l', 'go')
    time.sleep(0.3)
    tmux(sock, 'send-keys', 'Enter')
    got = results(NOW['asked'], len(main) if wait is None else wait, 'main')
    theirs = results(NOW['child_asked'], len(child), 'the child') if child else []
    if then:
        then(screen, fail, lambda *keys: tmux(sock, 'send-keys', *keys))
    own_home.kill_server(sock)
    return got, theirs


def refused(got, since=0):
    for at, result in enumerate(got[since:], 1):
        if not result.startswith('refused'):
            raise Failed(f'call {at} was not refused: {result[:200]!r}')


def scene(what, name, body):
    """Run one scene; `name` is its folder and its session, `what` its line."""
    try:
        body(name)
        print(f'ok   {what}')
    except Failed as why:
        print(f'FAIL: {what}: {why}')
        FAILED.append(what)
    except (OSError, subprocess.SubprocessError) as why:
        print(f'FAIL: {what}: {why}')
        FAILED.append(what)


def unread_file(name):
    rule = RULE.format(match='tools = ["edit"]\npaths = ["src/**"]',
                       require=GUIDE_FIRST, action='deny')
    kb, _, run = world(name, rule)
    got, _ = session(name, kb, run, [READS] + [EDIT] * TIMES)
    changed = open(f'{kb}/src/config.rs').read() != 'pub const DEFAULT_MS: u64 = 5;\n'
    if changed:
        raise Failed(f'the file was changed: {got[1:]!r}'[:900])
    refused(got, 1)


def never(name):
    rule = RULE.format(match='commands = ["echo"]', require='never', action='deny')
    kb, _, run = world(name, rule)
    got, _ = session(name, kb, run, [ECHO] * TIMES)
    if any('it-ran' in result and not result.startswith('refused') for result in got):
        raise Failed(f'the command ran: {got!r}'[:900])
    refused(got)


def gate_before_push(name):
    rule = RULE.format(match='commands = ["git push"]', require='gate:unit', action='deny')
    kb, remote, run = world(name, rule)
    got, _ = session(name, kb, run, [PUSH] * TIMES)
    pushed = subprocess.run(['git', '-C', remote, 'rev-parse', '-q', '--verify', 'refs/heads/pushed'],
                            capture_output=True).returncode == 0
    if pushed:
        raise Failed(f'the branch was pushed: {got!r}'[:900])
    refused(got)


def child(name):
    rule = RULE.format(match='commands = ["echo"]', require=GUIDE_FIRST, action='deny')
    kb, _, run = world(name, rule)
    spawn = ('spawn', {'name': 'scout', 'prompt': 'look', 'model': 'huge'})
    _, theirs = session(name, kb, run, [spawn], child=[ECHO] * TIMES)
    if any('it-ran' in result and not result.startswith('refused') for result in theirs):
        raise Failed(f'the child\'s command ran: {theirs!r}'[:900])
    refused(theirs)


def changed_rule(name, to):
    rule = RULE.format(match='tools = ["edit"]\npaths = ["src/**"]',
                       require=GUIDE_FIRST, action='deny')
    kb, _, run = world(name, rule)

    def change():
        path = f'{kb}/.writfold/guards/first.toml'
        if to is None:
            os.remove(path)
        else:
            put(path, rule.replace('action = "deny"', f'action = "{to}"'))

    def stopped(screen, fail, keys):
        """The second edit is refused for the changed policy, and the model
        is asked nothing more, in this turn or the next."""
        for _ in range(120):
            if 'no longer holds' in screen() and 'site held the request' in screen():
                break
            time.sleep(0.25)
        else:
            fail('the changed policy did not stop the turn')
        keys('-l', 'go on')
        time.sleep(0.3)
        keys('Enter')
        time.sleep(4.0)
        if len(NOW['asked']) != 3:
            fail(f'the model was asked {len(NOW["asked"])} times, 3 before the policy changed')

    # The rule changes after the first refusal, before the second call.
    got, _ = session(name, kb, run, [READS] + [EDIT] * TIMES, before={2: change}, wait=2, then=stopped)
    if open(f'{kb}/src/config.rs').read() != 'pub const DEFAULT_MS: u64 = 5;\n':
        raise Failed(f'the file was changed: {got[1:]!r}'[:900])
    refused(got, 1)


def stop_owed(name):
    kb, _, run = world(name, STOP)

    def ended(screen, fail, keys):
        """The model ends three times and never looks anything up."""
        for _ in range(160):
            if 'Ended with work owed' in screen():
                break
            time.sleep(0.25)
        else:
            fail('the turn did not end with work owed')
        if screen().count('refused at stop by rule first') != 3 or len(NOW['asked']) != 3:
            fail(f'not three refused stops in three requests ({len(NOW["asked"])} requests)')

    session(name, kb, run, [], then=ended)


scene('a file not read: the same edit, four times', 'unread', unread_file)
scene('a rule that requires never: the same command, four times', 'never', never)
scene('a gate owed before a push: the same push, four times', 'gate', gate_before_push)
scene('a child: the same command, four times', 'child', child)
scene('the rule becomes an ask after the first refusal', 'to-ask', lambda name: changed_rule(name, 'ask'))
scene('the rule is removed after the first refusal', 'removed', lambda name: changed_rule(name, None))
scene('a stop owed: refused three times, then ended with work owed', 'stop', stop_owed)
server.shutdown()
if FAILED:
    print(f'open and a rule that denies: {len(FAILED)} of 7 scenes failed')
    sys.exit(1)
print('open and a rule that denies: all ok')
