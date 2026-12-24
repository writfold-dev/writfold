"""Files named with `@` in a real session (#1043), through tmux.

    python3 at_paths.py path/to/writfold-agent path/to/writfold

A row is picked and a name is typed in full: both files go to the model with
their prompts, read by the harness. A pasted `@name`, a list closed with Esc
and a file a rule denies send no byte of a file.
"""
import http.server
import json
import os
import subprocess
import sys
import tempfile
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
ROOT = tempfile.mkdtemp()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
STREAMS = [open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()]
REQUESTS = []
SLOW = threading.Event()


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append((self.headers.get('Authorization'), self.rfile.read(length).decode()))
        stream = STREAMS[min(len(REQUESTS), len(STREAMS)) - 1]
        if SLOW.is_set():
            # A turn long enough to queue a prompt in.
            SLOW.clear()
            time.sleep(6)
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
put(f'{KB}/src/net/retry.rs', 'pub const RETRY_SENTINEL: u8 = 3;\n')
put(f'{KB}/README.md', 'README_SENTINEL\n')
# Three files of 200 KiB, more than one prompt may bring; a picture and a
# file that is not text.
for n in (1, 2, 3):
    put(f'{KB}/big{n}.txt', (f'BIG{n}' + 'x' * 995 + '\n') * 200)
for name, data in (('flag.png', b'\x89PNG\r\n\x1a\nPICTURE_SENTINEL'),
                   ('blob.bin', b'BINARY_SENTINEL\xff\x00')):
    with open(f'{KB}/{name}', 'wb') as out:
        out.write(data)
put(f'{KB}/gone.txt', 'GONE_SENTINEL\n')
DEEP = 'a_folder_with_a_long_name/another_folder/and_one_more_of_them/deep_leaf.rs'
put(f'{KB}/{DEEP}', 'leaf\n')
for n in range(130):
    put(f'{KB}/many/entry_{n:03}.txt', 'MANY_SENTINEL\n')
put(f'{KB}/.writfold/guards/no-secret-names.toml',
    'schema = "writfold-guard-rule/1"\nid = "no-secret-names"\nevent = "pre-tool-use"\n'
    'tools = ["search"]\npaths = ["secret", "secret/**"]\nrequire = ["never"]\naction = "deny"\n')
put(f'{KB}/secret/key.txt', 'DENIED_SENTINEL\n')
put(f'{KB}/.writfold/guards/no-secrets.toml',
    'schema = "writfold-guard-rule/1"\nid = "no-secrets"\nevent = "pre-tool-use"\n'
    'tools = ["read"]\npaths = ["secret/**"]\nrequire = ["never"]\naction = "deny"\n')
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


def wait(what, holds, tries=240):
    for _ in range(tries):
        time.sleep(0.25)
        if holds(screen()):
            print('ok  ', what)
            return
    fail(what)


def shows(text):
    return lambda rows: any(text in row for row in rows)


def keys(text):
    tmux('send-keys', '-l', text)


def paste(text):
    tmux('set-buffer', text)
    tmux('paste-buffer', '-p')


HOST = ('38;2;169;180;244', '\x1b[94m')


def toned(word):
    """The rows holding `word`, each with whether its last occurrence there
    starts in the host tone."""
    rows = tmux('capture-pane', '-p', '-e').splitlines()
    found = []
    for row in rows:
        at = row.rfind(word)
        if at >= 0:
            escape = row[:at].rfind('\x1b[')
            found.append(any(code in row[escape:at] for code in HOST))
    return found


def foot_rows():
    rows = screen()
    return [row.rstrip() for row in rows[-20:] if row.strip()]


def sent(what):
    """Send the prompt and give the request it made."""
    before = len(REQUESTS)
    tmux('send-keys', 'Enter')
    wait(what, lambda rows: len(REQUESTS) > before)
    wait('the turn ended', shows('» done'))
    time.sleep(0.5)
    return REQUESTS[-1][1]


def attached(body, path):
    return body.count(f'[attached with the prompt by the harness: read {path};')


def start(*how, env=''):
    tmux('new-session', '-d', '-x', '110', '-y', '50', '-c', KB, 'sh', '-c',
         f'{env} OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} '
         f'"{AGENT}" --kb "{KB}" --run {RUN} {" ".join(how)} --model openai; '
         'echo "exit=$?"; sleep 120')
    wait('the session is up', lambda rows: any('· esc esc rewind' in r or '- esc esc rewind' in r or '» idle' in r or '> idle' in r for r in rows))


def told(body):
    return json.loads(body)['input']


start('--session', 's-at')

keys('Explain @retr')
wait('the list shows the file', shows('❯ src/net/retry.rs'))
tmux('send-keys', 'Enter')
wait('the pick stands in the prompt', shows('Explain @src/net/retry.rs'))
if REQUESTS:
    fail('Enter on a row sent the prompt')
request = sent('a picked file is sent')
if attached(request, 'src/net/retry.rs') != 1 or 'RETRY_SENTINEL' not in request \
        or 'coverage=complete' not in request:
    fail('the request lacks the picked file')

keys('And @README.md too')
request = sent('a name typed in full is sent')
if attached(request, 'README.md') != 1 or 'README_SENTINEL' not in request:
    fail('the typed name was not attached')

paste('see @README.md')
keys(' ')
request = sent('a pasted name is sent')
if attached(request, 'README.md') != 1:
    fail('a pasted name read a file')

keys('plain @README.md')
wait('the list is open', shows('files · enter picks'))
tmux('send-keys', 'Escape')
wait('Esc closed it', lambda rows: not any('files · enter picks' in row for row in rows))
keys(' ok')
request = sent('a closed list is sent as text')
if attached(request, 'README.md') != 1:
    fail('a list closed with Esc attached its word')

keys('open @key')
wait('the list shows the denied file', shows('❯ secret/key.txt'))
tmux('send-keys', 'Tab')
wait('the pick stands', shows('open @secret/key.txt'))
request = sent('a denied file is sent with its refusal')
if '[not attached: secret/key.txt] refused:' not in request:
    fail('the model was not told of the refusal')
if any('DENIED_SENTINEL' in body for _, body in REQUESTS):
    fail('a denied byte reached the model')
for top in (ROOT, own_home.ROOT):
    for folder, _, files in os.walk(top):
        for name in files:
            path = os.path.join(folder, name)
            if '/secret/' in path or '/objects/' in path or not os.path.isfile(path):
                continue
            with open(path, 'rb') as file:
                if b'DENIED_SENTINEL' in file.read():
                    fail(f'a denied byte is kept in {path}')
print('ok   no denied byte is kept')

# A folder: Tab goes in, a space or Enter picks it, and it gives its names.
def last_attached():
    items = [json.dumps(item) for item in told(REQUESTS[-1][1])]
    return [item for item in items if 'attached' in item][-1]


keys('list @net')
wait('the folder is a row', shows('❯ src/net/'))
wait('Tab is said to go in', shows('tab go in'))
tmux('send-keys', 'Tab')
wait('the list is inside', shows('❯ src/net/retry.rs'))
wait('Tab is said to complete', shows('tab complete'))
print('\n'.join(foot_rows()))
keys(' ')
sent('a folder is sent')
item = last_attached()
if 'names under src/net/' not in item or 'retry.rs' not in item or 'RETRY_SENTINEL' in item:
    fail(f'the folder did not give its names alone: {item}')

keys('and @many')
wait('the large folder is a row', shows('❯ many/'))
tmux('send-keys', 'Enter')
wait('Enter picks the folder', shows('and @many/'))
sent('a large folder is sent')
item = last_attached()
if 'names under many/' not in item or 'coverage=partial' not in item or 'MANY_SENTINEL' in item:
    fail(f'a long listing is not partial: {item}')

keys('what is in @secret')
wait('the denied folder is a row', shows('❯ secret/'))
tmux('send-keys', 'Enter')
wait('the pick stands', shows('what is in @secret/'))
sent('a denied folder is sent with its refusal')
if '[not attached: secret/] refused:' not in REQUESTS[-1][1]:
    fail('the model was not told of the refusal of the listing')

# What one prompt may bring: the first file whole, the second in part, the
# third named; no byte of a picture or a binary; a file that has gone.
keys('@big1.txt @big2.txt @big3.txt ')
request = sent('three large files are sent')
items = [json.dumps(item) for item in told(request) if 'BIG' in json.dumps(item) or 'big3' in json.dumps(item)]
whole = [item for item in items if 'read big1.txt;' in item]
part = [item for item in items if 'read big2.txt;' in item]
if not whole or 'coverage=complete' not in whole[-1]:
    fail('the first file is not whole')
if not part or 'coverage=partial' not in part[-1] or 'next: read big2.txt L' not in part[-1]:
    fail('the second file is not cut with its next step')
if '[not attached: big3.txt] the 256 KiB of this prompt are used; next: read big3.txt' not in request \
        or 'BIG3x' in request:
    fail('the third file was not only named')
if sum(part[-1].count('x' * 995) for part in (whole, part)) > 263:
    fail('more than 256 KiB went with one prompt')

keys('@flag.png @blob.bin @gone.txt ')
wait('the names are in the prompt', shows('@gone.txt'))
os.remove(f'{KB}/gone.txt')
request = sent('what is not text and what has gone are sent')
if 'path only: an image' not in request or 'pictures are not sent to the model yet' not in request \
        or 'path only: not text' not in request:
    fail('the model was not told why only the paths came')
if '[not attached: gone.txt] error:' not in request:
    fail('the model was not told the file is gone')
if any(word in body for _, body in REQUESTS for word in ('PICTURE_SENTINEL', 'BINARY_SENTINEL', 'GONE_SENTINEL')):
    fail('a byte that should not be sent was sent')
if any('within:' in row for row in screen()):
    fail("the harness's own arguments show")

# A message typed during a turn: its file is read when it is released, with
# what was written to it meanwhile.
SLOW.set()
keys('take your time')
tmux('send-keys', 'Enter')
wait('the slow turn runs', lambda rows: not SLOW.is_set())
keys('then @retr')
wait('the list opens over a turn', shows('❯ src/net/retry.rs'))
tmux('send-keys', 'Enter')
wait('the pick stands', shows('then @src/net/retry.rs'))
tmux('send-keys', 'Enter')
wait('it waits', shows('then @src/net/retry.rs'))
put(f'{KB}/src/net/retry.rs', 'pub const RETRY_LATER: u8 = 4;\n')
before = len(REQUESTS)
wait('the queued message goes', lambda rows: len(REQUESTS) > before)
wait('the turn ended', shows('» done'))
time.sleep(0.5)
if 'RETRY_LATER' not in REQUESTS[-1][1]:
    fail('the file was not read at release')

# Each request begins with the one before it.
for (_, earlier), (_, later) in zip(REQUESTS, REQUESTS[1:]):
    if told(later)[:len(told(earlier))] != told(earlier):
        fail('an earlier input is not the start of the later one')
print('ok   the input only grows')

# A resumed session sends what the live one did, and reads no file again.
tmux('send-keys', 'C-c')
tmux('send-keys', 'C-c')
wait('it leaves', shows('exit=0'))
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
time.sleep(0.5)
put(f'{KB}/src/net/retry.rs', 'pub const RETRY_GONE: u8 = 5;\n')
live = told(REQUESTS[-1][1])
start('--resume', 's-at')
keys('after the resume')
request = sent('a resumed session sends')
# A resumed session says first that it is one; the rest is as it was.
if told(request)[1:len(live) + 1] != live or 'RETRY_GONE' in request:
    fail('the resumed session did not send what the live one did')



def foot():
    """The prompt and what stands under it, down to the status box."""
    rows = screen()
    prompt = max(i for i, row in enumerate(rows) if row.startswith('❯') and i and rows[i - 1].startswith('─'))
    box = next(i for i in range(prompt, len(rows)) if rows[i].startswith('╭'))
    return [row.rstrip() for row in rows[prompt:box]]


def frame(width, what, want):
    print(f'--- {width} columns, {what}')
    print('\n'.join(foot()))
    rows = [row for row in foot() if not row.startswith('─') and row]
    if rows != want:
        fail(f'the frame at {width} is not {want}')


for width in (80, 60):
    tmux('resize-window', '-x', str(width))
    time.sleep(1)
    keys('why @retry')
    wait('the list opens', shows('❯ src/net/retry.rs'))
    frame(width, 'the list', ['❯ why @retry', '  files · enter picks · esc closes', '❯ src/net/retry.rs'])
    tmux('send-keys', 'Enter')
    wait('the pick stands', shows('why @src/net/retry.rs'))
    time.sleep(0.5)
    frame(width, 'picked', ['❯ why @src/net/retry.rs'])
    status = [row for row in screen() if row.startswith('╰─')][-1]
    print(status)
    if not status.startswith('╰─ » done · 1 path goes with it · alt+enter a new line') \
            and not status.startswith('╰─ » idle · 1 path goes with it · alt+enter a new line'):
        fail(f'the status box at {width} does not count the path')
    if toned('@src/net/retry.rs')[-1:] != [True]:
        fail('the picked path is not in the host tone')
    tmux('send-keys', 'C-c')
    time.sleep(0.5)

# Pasted, it is text: not toned, not counted. One edit and Enter on the row
# makes it a path, in the prompt and once sent; the pasted twin stays plain.
paste('say @README.md or @README.m')
wait('the pasted words stand', shows('or @README.m'))
if any('path goes' in row for row in screen()) or toned('@README.m')[-1:] != [False]:
    fail('a pasted word is taken for a path')
keys('d')
wait('the edit opens the list', shows('files · enter picks'))
tmux('send-keys', 'Enter')
wait('the row makes it a path', shows('1 path goes with it'))
line = [row for row in tmux('capture-pane', '-p', '-e').splitlines() if 'say ' in row][-1]
if any(code in line.split(' or ')[0] for code in HOST) or toned('@README.md')[-1:] != [True]:
    fail(f'the tone is not on the picked word alone: {line!r}')
sent('the prompt with one picked path goes')
line = [row for row in tmux('capture-pane', '-p', '-e', '-S', '-200').splitlines() if 'say ' in row and 'or ' in row][-1]
before, after = line.split(' or ', 1)
if any(code in before for code in HOST) or not any(code in after for code in HOST):
    fail(f'the sent prompt is not toned as typed: {line!r}')
if any('path goes' in row for row in screen()[-6:]):
    fail('the count stays after the prompt went')

subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
time.sleep(0.5)

# With no colour the count is the sign, and the path is not marked.
start('--session', 's-mono', env='NO_COLOR=1')
keys('why @retry')
wait('the list opens', shows('src/net/retry.rs'))
tmux('send-keys', 'Enter')
wait('the count is drawn with no colour', shows('1 path goes with it'))
if toned('@src/net/retry.rs')[-1:] != [False]:
    fail('a path is coloured under NO_COLOR')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
time.sleep(0.5)

# A path too long for the row loses its front at a `/`; in ASCII what stands
# for it is `...`, never `~`.
for env, dots in (('', '…'), ('WRITFOLD_ASCII=1', '...')):
    start('--session', 's-cut' if env else 's-deep', env=env)
    tmux('resize-window', '-x', '60')
    time.sleep(1)
    keys('@deepleaf')
    wait('the loose letters find the file', shows('deep_leaf.rs'))
    print('\n'.join(row for row in screen() if 'deep_leaf' in row))
    lane = '> ' if env else '❯ '
    if not any(row.startswith(f'{lane}{dots}/') and row.endswith('/deep_leaf.rs') for row in screen()):
        fail('the long path is not cut at a slash')
    tmux('send-keys', 'Enter')
    wait('the count is in the status box', shows('1 path goes with it'))
    status = [row for row in screen() if '1 path goes with it' in row][-1]
    print(status)
    if env and not (status.startswith('+- > ') and ' - 1 path goes with it - ' in status and status.isascii()):
        fail('the ASCII status box does not count the path')
    subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
    time.sleep(0.5)
