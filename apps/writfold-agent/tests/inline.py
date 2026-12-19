"""Measure the inline terminal from outside, through tmux (#453).

    python3 inline.py path/to/writfold-agent [--keys N]

Runs `writfold-agent --load-live` (16 agents streaming 200 tokens a second,
one tool printing 10,000 lines a second, or a growing answer with
--load-text) in a tmux pane at 60 and 120 columns and reads the pane's
cells with `capture-pane`, so the time includes the PTY, tmux's emulator
and the capture itself: it is an upper bound on key to painted cell, the
opposite of the in-process load test's lower bound.

Reported per width and load: launch to first prompt over ten warm
launches, and key to painted cell over N keys typed every 97 ms, as
p50/p95/p99 in ms, with the machine's load average at the start.
"""
import os
import subprocess
import sys
import tempfile
import time

AGENT = os.path.abspath(sys.argv[1])
KEYS = int(sys.argv[sys.argv.index('--keys') + 1]) if '--keys' in sys.argv else 150
ROWS = 40
TYPED = 'abcdefghij界klmnopqrs'


def pct(samples, p):
    ordered = sorted(samples)
    return ordered[min(len(ordered) - 1, len(ordered) * p // 100)]


class Pane:
    def __init__(self, root, cols, args):
        self.sock = os.path.join(root, f'm-{cols}.sock')
        self.started = time.monotonic()
        self.tmux('new-session', '-d', '-x', str(cols), '-y', str(ROWS), AGENT, *args)

    def tmux(self, *command):
        return subprocess.check_output(['tmux', '-S', self.sock, '-f', '/dev/null', *command],
                                       timeout=5).decode('utf8')

    def prompt(self):
        """The prompt's text as painted, or None before the first frame."""
        rows = self.tmux('capture-pane', '-p').splitlines()
        for at, row in enumerate(rows):
            if row.startswith('❯'):
                text = row[2:]
                # An addressed prompt (`❯ To main │ draft`) shows the
                # draft after its address.
                if text.startswith('To ') and '│' in text:
                    text = text.split('│', 1)[1][1:]
                for rest in rows[at + 1:]:
                    if rest.startswith('─'):
                        return text.rstrip()
                    text += rest[2:]
        return None

    def until(self, draft):
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline:
            if self.prompt() == draft:
                return time.monotonic()
        raise RuntimeError(('lost key or missing paint', draft, self.prompt()))

    def close(self):
        subprocess.run(['tmux', '-S', self.sock, 'kill-server'], capture_output=True, timeout=5)


def launch(root, cols, extra):
    times = []
    for _ in range(10):
        pane = Pane(root, cols, ['--load-live', '5', *extra])
        try:
            times.append((pane.until('') - pane.started) * 1000)
        finally:
            pane.close()
    return times


def keys(root, cols, extra):
    pane = Pane(root, cols, ['--load-live', '600', *extra])
    samples, draft = [], ''
    try:
        pane.until('')
        for n in range(KEYS):
            if len(draft) >= 18:
                pane.tmux('send-keys', 'C-c')
                pane.until('')
                draft = ''
            key = TYPED[n % len(TYPED)]
            before = time.monotonic()
            pane.tmux('send-keys', '-l', key)
            draft += key
            samples.append((pane.until(draft) - before) * 1000)
            time.sleep(max(0.0, 0.097 - (time.monotonic() - before)))
    finally:
        pane.close()
    return samples


def switches(pid):
    total = 0
    for task in os.listdir(f'/proc/{pid}/task'):
        with open(f'/proc/{pid}/task/{task}/status') as status:
            total += sum(int(line.split()[1]) for line in status if 'ctxt_switches' in line)
    return total


def idle_wakeups(root):
    """Context switches over five seconds of a session waiting for its operator."""
    pane = Pane(root, 100, ['--demo'])
    try:
        time.sleep(8)
        pid = int(subprocess.check_output(['pgrep', '-n', '-f', f'{AGENT} --demo']))
        before = switches(pid)
        time.sleep(5)
        return switches(pid) - before
    finally:
        pane.close()


def restored_after_panic(root):
    """A worker thread panics a second in (the process aborts): the terminal
    must be given back first, so its tty is in cooked mode afterwards."""
    sock = os.path.join(root, 'panic.sock')
    tmux = ['tmux', '-S', sock, '-f', '/dev/null']
    script = f'{AGENT} --load-live 30 --load-panic 2>/dev/null; stty -a; sleep 20'
    subprocess.check_call([*tmux, 'new-session', '-d', '-x', '100', '-y', '40', 'sh', '-c', script])
    try:
        time.sleep(4)
        shown = subprocess.check_output([*tmux, 'capture-pane', '-p']).decode()
        return 'icanon' in shown and '-icanon' not in shown
    finally:
        subprocess.run([*tmux, 'kill-server'], capture_output=True, timeout=5)


def main():
    load = os.getloadavg()[0]
    print(f'host load average {load:.1f} on {os.cpu_count()} threads', flush=True)
    with tempfile.TemporaryDirectory() as root:
        for extra, name in (([], 'tool flood'), (['--load-text'], 'growing answer')):
            for cols in (60, 120):
                first = launch(root, cols, extra)
                typed = keys(root, cols, extra)
                print(f'{name} · {cols} cols · launch to first prompt p50/p95 '
                      f'{pct(first, 50):.1f}/{pct(first, 95):.1f} ms · key to painted cell '
                      f'p50/p95/p99 {pct(typed, 50):.1f}/{pct(typed, 95):.1f}/'
                      f'{pct(typed, 99):.1f} ms over {len(typed)} keys, none lost', flush=True)
                # Through tmux and its capture this is an upper bound, and a
                # shared host stalls it: the gate is the 50 ms bound; the 16
                # and 33 ms budgets are the in-process load test's
                # (`--load-test`), read with the load average above.
                failed = [text for ok, text in (
                    (pct(typed, 95) <= 50, 'key to painted cell p95 over 50 ms'),
                    (pct(first, 95) <= 50, 'launch to first prompt p95 over 50 ms')) if not ok]
                if failed:
                    sys.exit(f'{name} · {cols} cols: ' + ', '.join(failed))
        woke = idle_wakeups(root)
        print(f'idle · {woke} context switches in 5 s', flush=True)
        if woke:
            sys.exit('an idle session woke up')
        if not restored_after_panic(root):
            sys.exit('the terminal was not given back after a worker panic')
        print('worker panic · terminal given back', flush=True)


main()
