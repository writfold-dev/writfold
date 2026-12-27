"""Signing in from a terminal (RFC harness-login), through tmux.

    python3 login_pty.py path/to/writfold-agent path/to/writfold

Starts `writfold-agent --model openai` with no key anywhere, types /login,
continues with ChatGPT against an issuer on this machine by following the
short link, as a click does, and sends a prompt with the plan's token. Then it
pastes an API key (it must show as dots, is checked, and the row of the list
says so), sends a prompt with that, and
runs /status and /logout, which removes the credential and keeps the
registration. Needs `openssl` to sign the test issuer's id token. The key must be nowhere
on screen, in the project or in the journal; the file is mode 0600. Nothing
here calls OpenAI. Exits 1 on the first failure.
"""
import base64
import http.server
import json
import os
import shutil
import urllib.error
import urllib.request
import urllib.parse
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
KEY = 'sk-test-LOGIN-SENTINEL-0123456789'
CONFIG = None
ROOT = own_home.folder()
KB = os.path.join(ROOT, 'kb')
CONFIG = os.path.join(ROOT, 'cfg')
AUTH = os.path.join(CONFIG, 'writfold', 'auth.json')
SOCK = os.path.join(ROOT, 's.sock')
STREAMS = [open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()]
REQUESTS = []


ACCESS = 'at-test-ACCESS-0123456789'
REFRESH = 'rt-test-REFRESH-0123456789'
PLAN = 'chatgpt.tokens.use.direct'
SIGNER = os.path.join(HERE, '..', 'src', 'auth', 'tests', 'fixtures', 'test-only.der')
ASKED = []
REVOKED = []
CATALOG = []
MODELS = [{'slug': 'gpt-6.2-sol', 'visibility': 'list', 'default_reasoning_level': 'low'}, {'slug': 'hidden-one', 'visibility': 'hide'},
          {'slug': 'new-one', 'visibility': 'list'}]


def b64(data):
    return base64.urlsafe_b64encode(data).decode().rstrip('=')


def openssl(*args, data=b''):
    return subprocess.run(['openssl', *args], input=data, stdout=subprocess.PIPE, check=True).stdout


def modulus():
    text = openssl('rsa', '-inform', 'DER', '-in', SIGNER, '-noout', '-modulus').decode()
    return bytes.fromhex(text.strip().split('=')[1])


def jwt():
    asked = ASKED[-1]
    claims = {'iss': BASE, 'aud': 'oaiapp_TEST', 'exp': int(time.time()) + 3600, 'sub': 'user-1',
              'nonce': asked['nonce'][0], 'email': 'me@example.invalid'}
    head = {'alg': 'RS256', 'kid': 'test'}
    signed = f'{b64(json.dumps(head).encode())}.{b64(json.dumps(claims).encode())}'
    mark = openssl('dgst', '-sha256', '-sign', SIGNER, '-keyform', 'DER', data=signed.encode())
    return f'{signed}.{b64(mark)}'


class Handler(http.server.BaseHTTPRequestHandler):
    def answer(self, value):
        data = json.dumps(value).encode()
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        path, _, query = self.path.partition('?')
        if path == '/api/accounts/authorize':
            asked = urllib.parse.parse_qs(query)
            ASKED.append(asked)
            back = urllib.parse.urlencode({'code': 'good-code', 'state': asked['state'][0],
                                           'client_id': 'oaiapp_TEST'})
            self.send_response(302)
            self.send_header('Location', asked['redirect_uri'][0] + '?' + back)
            self.end_headers()
        elif path == '/models':
            CATALOG.append(self.headers.get('Authorization'))
            # The sign-in's check is answered; `/model`'s first read is not.
            if len(CATALOG) == 2:
                return self.send_error(503)
            self.answer({'models': MODELS})
        elif path == '/.well-known/openid-configuration':
            self.answer({'jwks_uri': f'{BASE}/keys',
                         'revocation_endpoint': f'{BASE}/api/accounts/oauth/revoke'})
        elif path == '/keys':
            self.answer({'keys': [{'kty': 'RSA', 'kid': 'test', 'n': b64(modulus()), 'e': 'AQAB'}]})
        else:
            self.send_error(404)

    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        body = self.rfile.read(length).decode()
        if self.path == '/api/accounts/oauth/token':
            return self.answer({'access_token': ACCESS, 'refresh_token': REFRESH, 'id_token': jwt(),
                                'expires_in': 3600, 'scope': f'openid {PLAN}'})
        if self.path == '/api/accounts/oauth/revoke':
            REVOKED.append(body)
            return self.answer({})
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
    own_home.kill_server(SOCK)
    shutil.rmtree(ROOT, ignore_errors=True)
    sys.exit(1)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if any(word in line for line in screen()):
            return
    fail(f'never showed: {word}')



def wait_for_row(words, tries=60):
    """A table's row, whatever the columns' widths are (#1130)."""
    for _ in range(tries):
        time.sleep(0.25)
        if any(words in ' '.join(line.split()) for line in screen()):
            return
    fail(f'never showed: {words}')


def gone(word, tries=20):
    for _ in range(tries):
        time.sleep(0.25)
        if not any(word in line for line in screen()):
            return
    fail(f'still showing: {word}')


# On a plan the harness asks `codex` what is left (#1115): never the
# operator's own.
put(f'{ROOT}/bin/codex', '#!/bin/sh\nexit 1\n')
os.chmod(f'{ROOT}/bin/codex', 0o755)

tmux('new-session', '-d', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
     f'PATH="{ROOT}/bin:$PATH" env -u OPENAI_API_KEY DISPLAY= WAYLAND_DISPLAY= WSL_DISTRO_NAME= WSL_INTEROP= '
     f'XDG_CONFIG_HOME="{CONFIG}" OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
     f'WRITFOLD_OPENAI_OAUTH_ISSUER={BASE} '
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-login --model openai; '
     'echo "exit=$?"; sleep 120')
time.sleep(1.0)
tmux('send-keys', '-l', '/login')
wait_for('sign in with ChatGPT or an API key')
tmux('send-keys', 'Enter')
wait_for_row('OpenAI ○ not signed in')
tmux('send-keys', 'Enter')
wait_for_row('1 Continue with ChatGPT')
wait_for_row('2 Paste an API key')
print('ok   the screen lists the provider and its ways in')
tmux('send-keys', '1')
wait_for('waiting for the browser')
time.sleep(0.5)
rows = [line.strip() for line in screen()]
link = next((line for line in rows if line.startswith('http://127.0.0.1:') and '?' not in line), None)
if link is None:
    fail('no short link on a row of its own')
forged = urllib.parse.urlencode({'code': 'evil', 'state': 'forged', 'client_id': 'x'})
try:
    urllib.request.urlopen(link.rsplit('/', 1)[0] + '/auth/callback?' + forged)
    fail('a forged state was accepted')
except urllib.error.HTTPError as error:
    if error.code != 400:
        fail(f'a forged state got {error.code}')
print('ok   the browser flow shows a short link and refuses a forged state')
urllib.request.urlopen(link).read()
wait_for('signed in · 2 models')
if ASKED[0]['client_id'] != ['dynamic_agent_client'] or ASKED[0]['code_challenge_method'] != ['S256']:
    fail(f'not a first registration with PKCE: {ASKED[0]}')
if 'chatgpt' not in open(AUTH).read():
    fail('the ChatGPT sign-in was not stored')
if oct(os.stat(AUTH).st_mode & 0o777) != '0o600':
    fail('the file is not 0600')
print('ok   the code was exchanged, the sign-in checked and stored')
tmux('send-keys', 'Escape')
wait_for('me@example.invalid')
tmux('send-keys', 'Escape')
gone('A key in the environment wins')
wait_for('signed in to OpenAI · 2 models')
tmux('send-keys', '-l', 'Say hello.')
tmux('send-keys', 'Enter')
wait_for('Café is open.')
if len(REQUESTS) != 1 or REQUESTS[0][0] != f'Bearer {ACCESS}':
    fail('the request did not carry the access token')
if [tool['type'] for tool in json.loads(REQUESTS[0][1])['tools']] != ['namespace']:
    fail('the tools are not grouped')
print('ok   one request on the plan, with its token and grouped tools')
tmux('send-keys', '-l', '/model ')
wait_for("your plan's models could not be read")
wait_for('gpt-6.3-astra  1.05M window')
tmux('send-keys', 'C-c')
time.sleep(0.5)
tmux('send-keys', '-l', '/model')
wait_for('the model and its effort')
tmux('send-keys', 'Enter')
wait_for('models your plan offers')
wait_for('window not known')
if any('hidden-one' in line for line in screen()):
    fail('a hidden model is listed')
if CATALOG != [f'Bearer {ACCESS}'] * 3:
    fail(f'the catalogue was asked {len(CATALOG)} times')
print('ok   the list is the plan\'s, and a failed read says so and is tried again')
tmux('send-keys', '-l', 'gpt-6.2')
time.sleep(0.5)
wait_for('Effort of gpt-6.2-sol')
# The level the plan's list says `default` stands for.
wait_for('(low)')
for _ in range(8):
    if any('▼ high' in line for line in screen()):
        break
    tmux('send-keys', 'Right')
    time.sleep(0.3)
tmux('send-keys', 'Enter')
wait_for('model gpt-6.2-sol · effort high · from the next request')
for word in ('auto asks beyond the work tree', 'gpt-6.2-sol high', 'Using ChatGPT plan'):
    for _ in range(60):
        if word in own_home.status_line('\n'.join(screen())):
            break
        time.sleep(0.25)
    else:
        fail(f'the status line never showed: {word}')
print('ok   a model and its effort are chosen on one screen')
tmux('send-keys', '-l', '/login')
wait_for('sign in with ChatGPT or an API key')
tmux('send-keys', 'Enter')
wait_for_row('OpenAI ● signed in ChatGPT plan')
tmux('send-keys', 'Enter')
wait_for_row('2 Paste an API key')
tmux('send-keys', 'Down')
tmux('send-keys', 'Enter')
wait_for('enter checks it')
tmux('send-keys', '-l', KEY)
time.sleep(0.5)
text = '\n'.join(screen())
if KEY in text or 'LOGIN-SENTINEL' in text:
    fail('the key is on the screen while typed')
if '\u2022' * 10 not in text:
    fail('the key is not masked as dots')
print('ok   the key is masked while typed')
tmux('send-keys', 'Enter')
wait_for('the key works · 2 models')
if KEY in '\n'.join(screen()) or CATALOG[-1] != f'Bearer {KEY}':
    fail('the check shows the key, or did not carry it')
tmux('send-keys', 'Escape')
wait_for_row('OpenAI ● signed in API key …6789')
tmux('send-keys', 'Escape')
gone('A key in the environment wins')
mode = oct(os.stat(AUTH).st_mode & 0o777)
if mode != '0o600':
    fail(f'the credential file is mode {mode}')
print('ok   the file is written, mode 0600')
tmux('send-keys', '-l', 'And again.')
tmux('send-keys', 'Enter')
for _ in range(60):
    time.sleep(0.25)
    if len(REQUESTS) == 2:
        break
if len(REQUESTS) != 2 or REQUESTS[1][0] != f'Bearer {KEY}':
    fail('the request did not carry the stored key')
asked = [(json.loads(body)['model'], json.loads(body).get('reasoning')) for _, body in REQUESTS]
if asked != [('gpt-6.3-astra', None), ('gpt-6.2-sol', {'effort': 'high'})]:
    fail(f'the requests named {asked}')
time.sleep(1.0)
print('ok   one request, with the stored key as the bearer')
JOURNAL = f'{KB}/.git/writfold/journal/session-s-login.jsonl'
before = open(JOURNAL).read()
tmux('send-keys', '-l', '/usage')
tmux('send-keys', 'Enter')
wait_for('usage · overview')
tmux('send-keys', '2')
wait_for('usage · session')
wait_for_row('reported 2')
wait_for_row('on gpt-6.2-sol 1')
tmux('send-keys', 'Escape')
time.sleep(0.5)
tmux('send-keys', '-l', '/status')
tmux('send-keys', 'Enter')
wait_for('signed in  a stored API key')
wait_for('gpt-6.2-sol · effort high (this session) · 1.05M window')
wait_for('s-login · new · 2 prompts')
wait_for('auto · change held')
# The clock's own lines go on while the session idles.
left = [line for line in open(JOURNAL).read()[len(before):].splitlines() if '"tick"' not in line]
if left or len(REQUESTS) != 2:
    fail(f'/usage or /status left something behind for the model: {left}')
print('ok   /usage and /status answer from what is held, and leave no event')
tmux('send-keys', '-l', '/logout')
tmux('send-keys', 'Enter')
wait_for('signed out')
kept = open(AUTH).read()
if KEY in kept or 'oaiapp_TEST' not in kept:
    fail('/logout must remove the credential and keep the registration')
print('ok   /logout removed the credential and kept the registration')
text = '\n'.join(screen())
for secret in (KEY, ACCESS, REFRESH):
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
                for secret in (KEY, ACCESS, REFRESH):
                    if secret.encode() in data:
                        fail(f'a secret is in {dirpath}/{name}')
print('ok   the key is in no file of the project, journal included')
journal = open(f'{KB}/.git/writfold/journal/session-s-login.jsonl').read()
for word in ('"auth_changed":"api_key"', '"auth_changed":"none"'):
    if word not in journal:
        fail(f'the journal has no {word}')
print('ok   the journal says the mode changed, and only the mode')
own_home.kill_server(SOCK)
shutil.rmtree(ROOT, ignore_errors=True)
