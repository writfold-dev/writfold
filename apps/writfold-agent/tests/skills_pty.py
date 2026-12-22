"""Skills and session start from a real terminal (#466), through tmux.

    python3 skills_pty.py path/to/writfold-agent path/to/writfold

Builds a throwaway KB with a skill that has a plan template, a second skill a
rule owes before `src/` is read, and a script that reads `src/` (the host
loads the owed skill and refuses once), asks for the first skill twice and
for one that is not declared. Runs `writfold-agent --script` in a tmux pane
and checks the screen: the start packet, the host's load of the owed skill,
the digest-pinned skill result, the refusal that lists the declared skills,
and the end of the run. Then checks the session ledger: one `skill` line for
each load that happened. Exits 1 on the first failure.
"""
import json
import os
import subprocess
import sys
import tempfile
import time

# These look at the shell's scrollback; the full screen is full_pty.py's.
os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = os.path.abspath(sys.argv[1])
WRITFOLD = os.path.abspath(sys.argv[2])
ROOT = tempfile.mkdtemp()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)


def run(*cmd, cwd=KB):
    return subprocess.check_output(cmd, cwd=cwd, text=True, stderr=subprocess.STDOUT)


os.makedirs(KB)
run('git', 'init', '-q')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/src/config.rs', 'pub const MAX: u8 = 3;\n')
put(f'{KB}/.writfold/skills/review.toml',
    'schema = "writfold-skill/1"\nid = "review"\nplan = "rev"\ninstructions = "Read the diff.\\n"\n')
put(f'{KB}/.writfold/skills/notes.toml',
    'schema = "writfold-skill/1"\nid = "notes"\ninstructions = "Keep notes.\\n"\n')
put(f'{KB}/.writfold/plans/rev.toml', 'schema = "writfold-plan/1"\nname = "rev"\nsteps = ["look:"]\n')
put(f'{KB}/.writfold/guards/notes-first.toml',
    'schema = "writfold-guard-rule/1"\nid = "notes-first"\nevent = "pre-tool-use"\n'
    'tools = ["read"]\npaths = ["src/**"]\nrequire = ["saw:skill:notes"]\naction = "deny"\n')
call = lambda tool, subject: {'call': {'tool': tool, 'kind': tool, 'subject': subject}}
put(f'{KB}/script.json', json.dumps({'prompt': 'Review it.', 'turns': [
    [call('read', 'src/config.rs')],
    [call('read', 'src/config.rs')],
    [call('skill', 'review')],
    [call('skill', 'review')],
    [call('skill', 'nothing')],
    [{'text': 'Done.'}, 'done'],
]}))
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


# The script run ends the process; keep the pane so the screen can be read.
tmux('new-session', '-d', '-x', '110', '-y', '60', '-c', KB, 'sh', '-c',
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-pty --script "{KB}/script.json"; '
     'echo "exit=$?"; sleep 120')
for _ in range(60):
    time.sleep(0.5)
    try:
        if any(line.startswith('exit=') for line in screen()):
            break
    except subprocess.CalledProcessError:
        break
else:
    fail('the run did not end')
text = '\n'.join(screen())
wanted = ['Session(start)', '✗ refused at pre-tool',
          'this call owes the skill notes: the harness loaded it',
          '● Read(src/config.rs)', '● Skill(review)', 'skill:review@',
          '● Skill(nothing)', 'skill nothing is not declared; declared skills: notes, review',
          'next: skill notes', 'status: done', 'exit=0']
rest = text
for word in wanted:
    at = rest.find(word)
    if at < 0:
        fail(f'missing or out of order: {word}')
    rest = rest[at + len(word):]
    print('ok  ', word)
ledger = open(f'{KB}/.git/writfold/sessions/s-pty.jsonl').read().splitlines()
kinds = [json.loads(line)['kind'] for line in ledger]
if kinds != ['skill', 'file.read', 'skill', 'skill']:
    fail(f'ledger kinds {kinds}')
print('ok   ledger kinds', kinds)
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
