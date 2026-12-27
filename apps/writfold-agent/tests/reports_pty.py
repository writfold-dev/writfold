"""Report drafts from a terminal (#890), through tmux.

    python3 reports_pty.py path/to/writfold-agent path/to/writfold

A draft made with `kb report draft` is listed under `/reports`; its box shows
the bytes `kb reports show --posted` prints; it is kept, read in the pager,
edited in the operator's editor (an interrupt that comes meanwhile does not
end the session), and dropped, with no request made and
`gh` asked only whether it is signed in. Then, with a stub `gh` on the path and no other: posted (the bytes
it got are the bytes shown), already on the tracker, `create` failing after it
was asked (never told as nothing posted), looked up by the list, no sign-in,
and a guard rule that refuses. `GH_HOST` and `GH_REPO` point elsewhere and the
stub checks that neither reaches it. Nothing
reaches a real tracker. Everything is in a temporary folder, the home folder
too (`own_home`, #1032). Exits 1 on the first failure.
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

os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = own_home.binary(1)
WRITFOLD = own_home.binary(2)
ROOT = tempfile.mkdtemp()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
BIN = os.path.join(ROOT, 'bin')
RAN = os.path.join(ROOT, 'gh-ran')
REQUESTS = []

HOMES = {name: os.environ[name] for name in own_home.FOLDERS}
ELSEWHERE = {'GH_HOST': 'github.example', 'GH_REPO': 'someone/else'}


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        REQUESTS.append(self.path)
        self.send_response(500)
        self.end_headers()

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'


def put(path, text, mode=0o644):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)
    os.chmod(path, mode)


def run(*cmd):
    return subprocess.check_output(cmd, cwd=KB, text=True, stderr=subprocess.STDOUT)


os.makedirs(KB)
# Opening a box asks `gh` whether it is signed in, on this machine only.
# Anything else it is asked here is a failure.
put(f'{BIN}/gh', f'#!/bin/sh\n[ "$1 $2" = "auth token" ] && exit 0\ntouch \'{RAN}\'\nexit 1\n', 0o755)
run('git', 'init', '-q', '-b', 'main')
put(f'{KB}/inventory/assets/.gitkeep', '')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
out = run(WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo', '--task', 'review',
          '--note', 'start')
RUN = next(word for word in out.split() if word.startswith('run-'))
run(WRITFOLD, 'kb', 'report', 'draft', '--about', 'search', '--kind', 'bug',
    '--title', 'A second call returns fewer rows', '--expected', 'Fourteen rows.',
    '--got', 'Nine rows under a whole receipt.')


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-S', '-200')


def fail(what):
    print('FAIL:', what)
    print(screen())
    own_home.kill_server(SOCK)
    sys.exit(1)


def until(word, tries=60):
    for _ in range(tries):
        if word in screen():
            return
        time.sleep(0.25)
    fail(f'never showed: {word}')


def keys(*names):
    for name in names:
        if own_home.WAITS in screen():
            own_home.box_takes_keys(screen)
        tmux('send-keys', name)
        time.sleep(0.3)


def line(words):
    tmux('send-keys', '-l', words)
    time.sleep(0.4)
    keys('Enter')


EDITOR = f'{BIN}/edit'
PRIVATE = os.path.join(os.environ['HOME'], 'private.rs')
# An interrupt that comes while the editor holds the terminal is the editor's
# and not the session's (#1545): the editor sends one to the session.
put(EDITOR, '#!/bin/sh\np=$PPID\n'
    'while [ "${p:-1}" -gt 1 ] && [ "$(ps -o comm= -p "$p")" != writfold-agent ]; do\n'
    '  p=$(ps -o ppid= -p "$p" | tr -d " ")\ndone\n'
    '[ "${p:-1}" -gt 1 ] || exit 3\nkill -INT "$p"\nsleep 0.7\n'
    'sed -i "s|^Nine rows under a whole receipt.|Eight rows, from $HOME/private.rs.|" "$1"\n', 0o755)
ID = run(WRITFOLD, 'kb', 'reports', 'list').split('report ')[1].split()[0]
POSTED = run(WRITFOLD, 'kb', 'reports', 'show', ID, '--posted')

assignments = ' '.join(f'{name}={value}' for name, value in (HOMES | ELSEWHERE).items())
command = (f'{assignments} VISUAL={EDITOR} PATH="{BIN}:$PATH" OPENAI_API_KEY=sk-test-PTY-SENTINEL-0123456789 '
           f'OPENAI_BASE_URL={BASE} "{AGENT}" --kb "{KB}" --run {RUN}')
tmux('new-session', '-d', '-x', '110', '-y', '60', '-c', KB, 'sh', '-c',
     command + '; echo "exit=$?"; sleep 120')
until('1 report draft waits')
line('/reports')
until(ID)
keys('Enter')
until('No, keep the draft')
shown = screen()
for row in POSTED.splitlines():
    if row and row not in shown:
        fail(f'the box does not show what would be posted: {row!r}')
print('ok   the box shows the bytes `reports show` prints')

keys('C-o')
until('as it would be posted')
keys('q')
until('No, keep the draft')
keys('Enter')
until(f'report {ID} kept; nothing was sent')
if 'No, keep the draft' in screen().split('kept; nothing was sent')[-1]:
    fail('the box stayed')
print('ok   read in the pager, then kept')

line('/reports')
until('enter reviews one')
keys('Enter')
until('No, keep the draft')
keys('4', 'Enter')
until('Eight rows, from')
NEW = run(WRITFOLD, 'kb', 'reports', 'show', ID, '--posted')
if 'Eight rows' not in NEW or PRIVATE in NEW or PRIVATE in screen():
    fail(f'the edit was not redacted: {NEW}')
for row in NEW.splitlines():
    if row and row not in screen():
        fail(f'the box does not show the new text: {row!r}')
print('ok   edited, redacted again, and shown again')
keys('3', 'Enter')
until(f'report {ID} dropped')
if 'dropped' not in run(WRITFOLD, 'kb', 'reports', 'list'):
    fail('the draft was not dropped')
line('/reports')
until('dropped')
print('ok   dropped, and the list says so')

if REQUESTS or os.path.exists(RAN):
    fail(f'something left: {REQUESTS}, gh ran: {os.path.exists(RAN)}')
print('ok   no request was made, and gh was asked for no issue')

# From here a stub `gh` answers. It keeps what it was given and says what
# the files in TRACKER tell it to.
TRACKER = f'{ROOT}/tracker'
ISSUES = 'https://github.com/writfold-dev/writfold/issues'
os.makedirs(TRACKER)
put(f'{BIN}/gh', f"""#!/usr/bin/env python3
import glob, json, os, sys
AT = {TRACKER!r}
_, *args = sys.argv
with open(AT + '/calls', 'a') as out:
    out.write(json.dumps(args) + '\\n')
if args[:2] == ['auth', 'token']:
    sys.exit(4 if os.path.exists(AT + '/signed-out') else 0)
if os.path.exists(AT + '/signed-out'):
    sys.exit(4)
def value(flag):
    return args[args.index(flag) + 1]
if 'GH_HOST' in os.environ or 'GH_REPO' in os.environ:
    open(AT + '/leaked', 'w').write('yes')
found = open(AT + '/match').read() if os.path.exists(AT + '/match') else ''
if args[:2] == ['issue', 'list']:
    words = 'fingerprint: ' + value('--search').split()[0]
    print(json.dumps([{{'url': found, 'body': words}}] if found else []))
elif args[0] == 'api':
    body = open(AT + '/body').read()
    print(json.dumps([{{'html_url': found, 'body': body}}] if found else []))
elif args[:2] == ['issue', 'create']:
    assert value('--body-file') == '-'
    body = sys.stdin.buffer.read()
    open(AT + '/body', 'wb').write(body)
    open(AT + '/title', 'w').write(value('--title'))
    # A failure after the request: the tracker has it all the same.
    if os.path.exists(AT + '/refuse'):
        sys.exit(1)
    journal = ''.join(open(f).read() for f in glob.glob({KB!r} + '/.git/writfold/journal/*') if os.path.isfile(f))
    open(AT + '/journaled', 'w').write('yes' if '"sending"' in journal else 'no')
    print('{ISSUES}/7')
elif args[:2] == ['issue', 'view']:
    print(json.dumps({{'title': open(AT + '/title').read(), 'body': open(AT + '/body').read()}}))
""", 0o755)


def drafted(got):
    out = run(WRITFOLD, 'kb', 'report', 'draft', '--about', 'search', '--kind', 'bug',
              '--title', f'About {got}', '--expected', 'Rows.', '--got', got)
    return out.split('report ')[1].split()[0]


def state(report):
    listed = run(WRITFOLD, 'kb', 'reports', 'list')
    return next(row for row in listed.splitlines() if report in row)


def flag(name, text=None):
    path = f'{TRACKER}/{name}'
    if text is None:
        if os.path.exists(path):
            os.remove(path)
    else:
        put(path, text)


def calls(verb):
    path = f'{TRACKER}/calls'
    rows = open(path).read().splitlines() if os.path.exists(path) else []
    return [json.loads(row) for row in rows if json.loads(row)[:2] == ['issue', verb]]


def review_line(report):
    tmux('send-keys', '-N', '60', 'BSpace')
    time.sleep(0.4)
    line(f'/reports {report}')


def review(report):
    review_line(report)
    until(f'Report(send {report})')


posted = drafted('one row short')
review(posted)
wanted = run(WRITFOLD, 'kb', 'reports', 'show', posted, '--posted')
keys('y')
if calls('create'):
    fail('y posted by itself')
keys('Enter')
until(f'Report(sent {posted})')
until(f'{ISSUES}/7')
if open(f'{TRACKER}/body').read() != wanted:
    fail('gh did not get the bytes that were shown')
if open(f'{TRACKER}/journaled').read() != 'yes':
    fail('the send was not in the journal before the post')
search = calls('list')[0]
if search[search.index('--search') + 1] != f'{posted} in:body':
    fail(f'the search sent more than the fingerprint: {search}')
if 'sent' not in state(posted):
    fail(state(posted))
print('ok   posted: the bytes shown, journaled first, read back')

known = drafted('two rows short')
flag('match', f'{ISSUES}/3')
made = len(calls('create'))
review(known)
keys('y', 'Enter')
until(f'Report(not sent {known})')
until('the same fingerprint')
if len(calls('create')) != made or 'known' not in state(known):
    fail(state(known))
flag('match')
print('ok   already on the tracker: marked, nothing posted')

failing = drafted('three rows short')
flag('refuse', '')
review(failing)
keys('y', 'Enter')
until(f'Report(not confirmed {failing})')
until('gh exited 1')
if 'sending' not in json.load(open(f'{KB}/.git/writfold/reports/{failing}.json'))['state']:
    fail(state(failing))
flag('refuse')
print('ok   a failed post is told as not confirmed, not as nothing posted')

made = len(calls('create'))
searched = len(calls('list'))
review_line(failing)
until('the draft waits again')
flag('refuse', '')
review(failing)
keys('y', 'Enter')
until('it may be on the tracker')
made += 1
searched += 1
flag('refuse')
flag('match', f'{ISSUES}/7')
review_line(failing)
until('the draft is marked sent')
if len(calls('create')) != made or 'sent' not in state(failing):
    fail(state(failing))
if len(calls('list')) != searched:
    fail('the look after a send used the search')
flag('match')
print('ok   an unconfirmed send is looked up in the list, not posted again')

browser = drafted('four rows short')
flag('signed-out', '')
review(browser)
until('Open it in the browser, filled in')
keys('y', 'Enter')
until('the draft is marked opened')
until('issues/new?labels=agent-report')
if 'opened' not in state(browser) or len(calls('create')) != made:
    fail(state(browser))
flag('signed-out')
print('ok   without a sign-in: the address, and marked opened')

# A label makes five drafts at most.
os.remove(f'{KB}/.git/writfold/reports/{posted}.json')
refused = drafted('five rows short')
put(f'{KB}/.writfold/guards/no-posts.toml',
    'schema = "writfold-guard-rule/1"\nid = "no-posts"\nevent = "pre-tool-use"\n'
    'tools = ["publish"]\nrequire = ["never"]\naction = "deny"\ndescription = "nothing is posted here"\n')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'rule')
tmux('send-keys', 'C-c')
time.sleep(0.4)
tmux('send-keys', 'C-c')
until('exit=')
own_home.kill_server(SOCK)
tmux('new-session', '-d', '-x', '110', '-y', '60', '-c', KB, 'sh', '-c',
     command + '; echo "exit=$?"; sleep 120')
until('report draft', 240)
review(refused)
searched = len(calls('list'))
keys('y', 'Enter')
until('a guard rule does not allow it')
if len(calls('list')) != searched or 'draft' not in state(refused):
    fail(f'a refused send reached gh: {state(refused)}')
if REQUESTS:
    fail(f'a model request was made: {REQUESTS}')
own_home.kill_server(SOCK)
print('ok   a guard rule refuses the send before anything leaves')
if os.path.exists(f'{TRACKER}/leaked'):
    fail('gh was given GH_HOST or GH_REPO')
for row in open(f'{TRACKER}/calls').read().splitlines():
    args = json.loads(row)
    named = args[args.index('--repo') + 1] if '--repo' in args else None
    host = args[args.index('--hostname') + 1] if '--hostname' in args else None
    if named != 'github.com/writfold-dev/writfold' and host != 'github.com':
        fail(f'a call without the host: {args}')
print('ok   every call names github.com, whatever gh points at')

# `held` and `off` (#892). The drafts are made under the session's own label,
# as its report tool makes them.
HARNESS = f"{os.environ['HOME']}/.config/writfold/harness.toml"


def session(label, effects):
    put(HARNESS, 'schema = "writfold-harness/1"\n[effects]\n' + effects
        + '\n[reports]\ndeny = "report-deny.toml"\n')
    tmux('new-session', '-d', '-x', '110', '-y', '60', '-c', KB, 'sh', '-c',
         f'{command} --session {label}; echo "exit=$?"; sleep 120')
    # The opening names the branch: the session is up, and has looked.
    until('main', 240)


def drafted_in(label, got):
    os.environ['WRITFOLD_SESSION'] = label
    try:
        return drafted(got)
    finally:
        del os.environ['WRITFOLD_SESSION']


os.remove(f'{KB}/.writfold/guards/no-posts.toml')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'no rule')
for kept in os.listdir(f'{KB}/.git/writfold/reports'):
    os.remove(f'{KB}/.git/writfold/reports/{kept}')
put(f"{os.environ['HOME']}/.config/writfold/report-deny.toml",
    'schema = "writfold-deny/1"\naudience = "report"\nrules = ["codename: bluefin"]\n')
made = len(calls('create'))
session('s-held', 'report = "held"')
clean = drafted_in('s-held', 'six rows short')
until(f'Report(sent {clean})', 240)
until('held by your file')
until('six rows short')
if len(calls('create')) != made + 1 or 'sent' not in state(clean):
    fail(state(clean))
print('ok   held: posted when idle, printed whole')

# The list is broken after the session has read it: what it held back it
# still holds back, and nothing is asked of gh.
put(f"{os.environ['HOME']}/.config/writfold/report-deny.toml", 'not a list')
asked = len(open(f'{TRACKER}/calls').read().splitlines())
hit = drafted_in('s-held', 'the bluefin rows are short')
until(f'so it waits for you: /reports {hit}', 240)
review(hit)
until('line ')
if 'Yes, post this report' in screen().split(f'Report(send {hit})')[-1]:
    fail('a hit kept the first option')
if len(open(f'{TRACKER}/calls').read().splitlines()) != asked or 'draft' not in state(hit):
    fail(f'a draft the list held back reached gh: {state(hit)}')
own_home.kill_server(SOCK)
print('ok   held: a hit waits, the box offers no post and gh is not run, the list broken since')
tmux('new-session', '-d', '-x', '110', '-y', '60', '-c', KB, 'sh', '-c',
     f'{command} --session s-broken; echo "exit=$?"; sleep 120')
until('report-deny.toml', 240)
until('exit=')
own_home.kill_server(SOCK)
print('ok   a session does not start over a list that cannot be read')
put(f"{os.environ['HOME']}/.config/writfold/report-deny.toml",
    'schema = "writfold-deny/1"\naudience = "report"\nrules = ["codename: bluefin"]\n')

session('s-off', 'report = "off"')
off = drafted_in('s-off', 'seven rows short')
review_line(off)
until('reports are off')
time.sleep(1.5)
if len(calls('create')) != made + 1 or 'draft' not in state(off):
    fail(state(off))
own_home.kill_server(SOCK)
print('ok   off: nothing is posted, and the box says so')
