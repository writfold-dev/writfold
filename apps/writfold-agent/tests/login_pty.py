"""Signing in from a terminal (RFC harness-login), through tmux.

    python3 login_pty.py path/to/writfold-agent path/to/writfold

Starts `writfold-agent --model openai` with no key anywhere, types /login,
chooses "Use an API key", types a key (it must show as dots), then sends one
prompt to a provider on this machine and checks the request carried the key.
Then /status, and /logout, which removes the file. The key must be nowhere
on screen, in the project or in the journal; the file is mode 0600. Nothing
here calls OpenAI. Exits 1 on the first failure.
"""
import base64
import http.server
import json
import os
import shutil
import urllib.request
import urllib.parse
import subprocess
import sys
import tempfile
import threading
import time

AGENT = os.path.abspath(sys.argv[1])
WRITFOLD = os.path.abspath(sys.argv[2])
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-LOGIN-SENTINEL-0123456789'
CONFIG = None
ROOT = tempfile.mkdtemp()
KB = os.path.join(ROOT, 'kb')
CONFIG = os.path.join(ROOT, 'cfg')
AUTH = os.path.join(CONFIG, 'writfold', 'auth.json')
SOCK = os.path.join(ROOT, 's.sock')
STREAMS = [open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()]
REQUESTS = []


MINTED = 'sk-test-MINTED-0123456789'
REFRESH = 'rt-test-REFRESH-0123456789'


def jwt():
    def part(value):
        return base64.urlsafe_b64encode(json.dumps(value).encode()).decode().rstrip('=')
    return f"{part({'alg': 'none'})}.{part({'exp': int(time.time()) + 3600, 'email': 'me@example.invalid'})}.sig"


class Handler(http.server.BaseHTTPRequestHandler):
    def issuer(self, body):
        if 'grant_type=authorization_code' in body:
            reply = {'id_token': jwt(), 'refresh_token': REFRESH}
        else:
            reply = {'access_token': MINTED}
        data = json.dumps(reply).encode()
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        body = self.rfile.read(length).decode()
        if self.path == '/oauth/token':
            return self.issuer(body)
        REQUESTS.append((self.headers.get('Authorization'), body))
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
run('git', 'init', '-q')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/src/config.rs', 'pub const DEFAULT_MS: u64 = 5;\n')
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
    shutil.rmtree(ROOT, ignore_errors=True)
    sys.exit(1)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if any(word in line for line in screen()):
            return
    fail(f'never showed: {word}')



def gone(word, tries=20):
    for _ in range(tries):
        time.sleep(0.25)
        if not any(word in line for line in screen()):
            return
    fail(f'still showing: {word}')


tmux('new-session', '-d', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
     f'env -u OPENAI_API_KEY DISPLAY= WAYLAND_DISPLAY= WSL_DISTRO_NAME= WSL_INTEROP= '
     f'XDG_CONFIG_HOME="{CONFIG}" OPENAI_BASE_URL={BASE} '
     f'WRITFOLD_OPENAI_OAUTH_CLIENT_ID=app_TEST WRITFOLD_OPENAI_OAUTH_ISSUER={BASE} '
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-login --model openai; '
     'echo "exit=$?"; sleep 120')
time.sleep(1.0)
tmux('send-keys', '-l', '/login')
wait_for('sign in with ChatGPT or an API key')
tmux('send-keys', 'Enter')
wait_for('Sign in to OpenAI')
wait_for('3. Use an API key')
print('ok   the box lists the methods')
tmux('send-keys', 'Enter')
wait_for('oauth/authorize')
time.sleep(0.5)
rows = [line.strip() for line in screen()]
at = next(i for i, line in enumerate(rows) if 'go to this address' in line or 'Open this address' in line)
url = ''
for line in rows[at + 1:]:
    if not line or line.startswith('waiting for you'):
        break
    url += line
query = urllib.parse.parse_qs(urllib.parse.urlparse(url).query)
if query['code_challenge_method'] != ['S256'] or query['client_id'] != ['app_TEST']:
    fail(f'the address is not a PKCE request: {url}')
forged = urllib.parse.urlencode({'code': 'evil', 'state': 'forged'})
try:
    urllib.request.urlopen(query['redirect_uri'][0] + '?' + forged)
    fail('a forged state was accepted')
except urllib.error.HTTPError as error:
    if error.code != 400:
        fail(f'a forged state got {error.code}')
print('ok   the browser flow shows its address and refuses a forged state')
good = urllib.parse.urlencode({'code': 'good-code', 'state': query['state'][0]})
urllib.request.urlopen(query['redirect_uri'][0] + '?' + good).read()
wait_for('signed in with ChatGPT as me@example.invalid')
if 'chatgpt' not in open(AUTH).read():
    fail('the ChatGPT sign-in was not stored')
if oct(os.stat(AUTH).st_mode & 0o777) != '0o600':
    fail('the file is not 0600')
print('ok   the code was exchanged and the sign-in stored')
tmux('send-keys', '-l', '/login')
wait_for('sign in with ChatGPT or an API key')
tmux('send-keys', 'Enter')
wait_for('Sign in to OpenAI')
tmux('send-keys', 'Down')
tmux('send-keys', 'Down')
tmux('send-keys', 'Enter')
wait_for('input is hidden')
tmux('send-keys', '-l', KEY)
time.sleep(0.5)
text = '\n'.join(screen())
if KEY in text or 'LOGIN-SENTINEL' in text:
    fail('the key is on the screen while typed')
if '\u2022' * 10 not in text:
    fail('the key is not masked as dots')
print('ok   the key is masked while typed')
tmux('send-keys', 'Enter')
wait_for('signed in with an API key')
mode = oct(os.stat(AUTH).st_mode & 0o777)
if mode != '0o600':
    fail(f'the credential file is mode {mode}')
print('ok   the file is written, mode 0600')
tmux('send-keys', '-l', 'Say hello.')
tmux('send-keys', 'Enter')
wait_for('Café is open.')
if len(REQUESTS) != 1 or REQUESTS[0][0] != f'Bearer {KEY}':
    fail(f'the request did not carry the stored key: {REQUESTS}')
print('ok   one request, with the stored key as the bearer')
tmux('send-keys', '-l', '/status')
tmux('send-keys', 'Enter')
wait_for('signed in with a stored API key')
tmux('send-keys', '-l', '/logout')
tmux('send-keys', 'Enter')
wait_for('signed out')
if os.path.exists(AUTH):
    fail('the credential file is still there after /logout')
print('ok   /logout removed the file')
text = '\n'.join(screen())
for secret in (KEY, MINTED, REFRESH):
    if secret in text:
        fail('a secret is on the screen')
tmux('send-keys', 'C-c')
tmux('send-keys', 'C-c')
wait_for('exit=')
for base in (KB,):
    for dirpath, _, names in os.walk(base):
        for name in names:
            with open(os.path.join(dirpath, name), 'rb') as handle:
                data = handle.read()
                for secret in (KEY, MINTED, REFRESH):
                    if secret.encode() in data:
                        fail(f'a secret is in {dirpath}/{name}')
print('ok   the key is in no file of the project, journal included')
journal = open(f'{KB}/.git/writfold/journal/session-s-login.jsonl').read()
for word in ('"auth_changed":"api_key"', '"auth_changed":"none"'):
    if word not in journal:
        fail(f'the journal has no {word}')
print('ok   the journal says the mode changed, and only the mode')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
shutil.rmtree(ROOT, ignore_errors=True)
