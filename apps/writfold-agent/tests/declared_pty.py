"""The declared skills and agent profiles from a terminal (#851), through tmux.

    python3 declared_pty.py path/to/writfold-agent path/to/writfold

Against a server on this machine: `/skills` lists a skill and one whose file
does not parse; Ctrl+O reads the first and loads nothing; Enter loads it, it
goes out with the next request, and a call that a rule holds until the skill
is loaded then passes with no refusal; loading it again does nothing;
`/agents` says there is none. Then `/diff` (#856) and `/kb` (#857): each is
shown, and neither reaches the ledger or the next request. Exits 1 on the first failure.
"""
import http.server
import json
import os
import subprocess
import sys
import tempfile
import threading
import time

# These look at the shell's scrollback; the full screen is full_pty.py's.
os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = os.path.abspath(sys.argv[1])
WRITFOLD = os.path.abspath(sys.argv[2])
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = tempfile.mkdtemp()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
STREAMS = [open(os.path.join(FIXTURES, name), 'rb').read() for name in ('call.sse', 'text.sse')]
REQUESTS = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append((self.headers.get('Authorization'), self.rfile.read(length).decode()))
        SLOW.wait(20)
        stream = STREAMS[min(len(REQUESTS), len(STREAMS)) - 1]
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


def run(*cmd, cwd=KB):
    return subprocess.check_output(cmd, cwd=cwd, text=True, stderr=subprocess.STDOUT)


os.makedirs(KB)
run('git', 'init', '-q', '-b', 'fix/limit')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/src/config.rs', 'pub const DEFAULT_MS: u64 = 5;\n')
put(f'{KB}/.writfold/skills/notes.toml',
    'schema = "writfold-skill/1"\nid = "notes"\ninstructions = "Keep notes.\\n"\n')
put(f'{KB}/.writfold/skills/broken.toml', 'not toml')
put(f'{KB}/.writfold/guards/notes-first.toml',
    'schema = "writfold-guard-rule/1"\nid = "notes-first"\nevent = "pre-tool-use"\n'
    'tools = ["read"]\npaths = ["src/**"]\nrequire = ["saw:skill:notes"]\naction = "deny"\n')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
out = subprocess.check_output([WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo',
                               '--task', 'review', '--note', 'start'], cwd=KB, text=True)
RUN = next(word for word in out.split() if word.startswith('run-'))


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-S', '-200').splitlines()


def fail(what):
    print('FAIL:', what)
    print('\n'.join(screen()))
    subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
    sys.exit(1)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if any(word in line for line in screen()):
            return
    fail(f'never showed: {word}')



JOURNALS = f'{KB}/.git/writfold/journal'
SLOW = threading.Event()
SLOW.set()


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


def bar(name):
    """The status box's place and facts, as they are now."""
    rows = pane(name).splitlines()
    return ' '.join(next((row for row in reversed(rows) if row.startswith(edge)), '') for edge in ('╭─', '│  '))


def until_bar(name, word):
    for _ in range(60):
        if word in bar(name):
            return
        time.sleep(0.25)
    print(pane(name))
    fail(f'{name}: the status box never said {word}')


def line(name, words):
    tmux('send-keys', '-t', name, '-l', words)
    time.sleep(0.4)
    tmux('send-keys', '-t', name, 'Enter')


def asked(count):
    for _ in range(60):
        if len(REQUESTS) >= count:
            return json.loads(REQUESTS[count - 1][1])['input']
        time.sleep(0.25)
    fail(f'request {count} was never sent')



def skills():
    path = f'{KB}/.git/writfold/sessions/s-skill.jsonl'
    lines = open(path).read().splitlines() if os.path.exists(path) else []
    return [line for line in lines if json.loads(line)['kind'] == 'skill']


start('one', f'--run {RUN} --session s-skill')
until_bar('one', 's-skill')
line('one', '/agents')
until('one', 'no agent profile is declared')
tmux('send-keys', '-t', 'one', 'C-c')
time.sleep(0.4)
line('one', '/skills')
until('one', 'skills · enter loads for main')
until('one', 'its file does not parse: cannot be loaded')
tmux('send-keys', '-t', 'one', 'C-o')
until('one', 'Keep notes.')
tmux('send-keys', '-t', 'one', 'q')
time.sleep(0.6)
if skills() or 'Skill(notes)' in pane('one'):
    fail('reading a skill loaded it')
print('ok   the lists, and a skill read without loading it')
tmux('send-keys', '-t', 'one', 'Enter')
until('one', '◆ Skill(notes) · loaded by you')
if len(skills()) != 1 or 'sha256:' not in skills()[0]:
    fail(f'one load must be one ledger line with the digest: {skills()}')
if REQUESTS:
    fail('a load sent a request')
print('ok   Enter loads it: one ledger line with its digest')
line('one', '/skills notes')
until('one', 'skill notes is already in the conversation')
if len(skills()) != 1:
    fail('it was loaded twice')
tmux('send-keys', '-t', 'one', '-l', '/skills ')
until('one', 'notes · loaded')
tmux('send-keys', '-t', 'one', 'C-c')
time.sleep(0.4)
print('ok   a held skill says so and is not loaded again')
line('one', 'Read the limit.')
until('one', 'Café is open.')
first = json.dumps(asked(1))
if first.count('Keep notes.') != 1 or first.index('Keep notes.') > first.index('Read the limit.'):
    fail(f'the first request must carry the skill once, before the prompt: {first}')
if 'refused' in pane('one'):
    fail('the call was refused')
print('ok   it went out with the prompt, and the call that needs it was not refused')


LEDGER = f'{KB}/.git/writfold/sessions/s-skill.jsonl'
before = open(LEDGER).read()
put(f'{KB}/src/config.rs', 'pub const DEFAULT_MS: u64 = 50;\n')
put(f'{KB}/notes.md', 'one\n')
line('one', '/diff')
until('one', 'against the work tree · 1 file · +1 −1 · 4 untracked')
until('one', '1 + pub const DEFAULT_MS: u64 = 50;')
until('one', 'notes.md · untracked · 1 line')
tmux('send-keys', '-t', 'one', 'q')
time.sleep(0.6)
print('ok   /diff shows the work tree against HEAD')
line('one', '/kb runs --open')
until('one', 'kb runs --open')
until('one', RUN)
line('one', '/kb find zzqqxx')
until('one', 'exit 2')
line('one', '/kb gate run unit')
until('one', '/kb only reads: run `writfold kb gate run unit` in a shell')
line('one', '/kb')
until('one', 'the verbs that read')
tmux('send-keys', '-t', 'one', 'q')
time.sleep(0.6)
if open(LEDGER).read() != before:
    fail('the operator\'s look wrote to the ledger')
count = len(REQUESTS)
line('one', 'Go on.')
for _ in range(60):
    if len(REQUESTS) > count:
        break
    time.sleep(0.25)
sent = json.dumps(asked(count + 1))
if 'untracked' in sent or 'zzqqxx' in sent or 'DEFAULT_MS: u64 = 50' in sent:
    fail(f'a look reached the model: {sent}')
print('ok   /kb reads, refuses a verb that writes, and neither reached the ledger or the model')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
