#!/usr/bin/env python3
"""Does a prompt cache key raise the cached share of a session's requests (#990)?

    python3 -I scripts/cache_probe.py target/release/writfold-agent [--yes]

Two sessions of the same size take turns, one with the key
(WRITFOLD_CACHE_KEY=1) and one without, with the same pause before every
request. The provider is reached with the stored sign-in (OPENAI_API_KEY and
OPENAI_BASE_URL are unset for the runs): the program reads it, this script
reads no sign-in file. Each session works in a temporary folder of its own,
without instruction files, and its recording is deleted with the folder.
Only counts from the responses are printed. Without --yes it says what it
would use and stops.
"""
import argparse
import json
import os
import secrets
import subprocess
import sys
import tempfile
import time

# The first turn's words: about 17,000 tokens. With the tools and the
# instructions a request then begins with about 20,000 to 30,000.
FILLER_LINES = 1100
# A session's second request differs from its first at the start (the row
# that says it was resumed), so two requests of each are not counted.
WARMUP = 2
ARMS = (('keyed', True), ('plain', False))
ASK = 'Reply with the one word ok. Use no tool.'


def filler():
    """Lines no other run has, so neither arm reads the other's cache."""
    mark = secrets.token_hex(8)
    lines = [f'row {mark} {n}: {secrets.token_hex(6)} is noted and needs no answer.'
             for n in range(FILLER_LINES)]
    return ASK + '\nThe rows below are padding.\n' + '\n'.join(lines)


def counts(recording):
    """The usage of every response in a recording."""
    out = []
    with open(recording, encoding='utf-8') as lines:
        for line in lines:
            for frame in json.loads(line)['response'].splitlines():
                if not frame.startswith('data: {'):
                    continue
                event = json.loads(frame[6:])
                if event.get('type') == 'response.completed':
                    usage = event['response']['usage']
                    parts = usage.get('input_tokens_details') or {}
                    out.append((usage.get('input_tokens'), parts.get('cached_tokens'),
                                parts.get('cache_write_tokens'), usage.get('output_tokens')))
    return out


class Arm:
    def __init__(self, name, keyed, folder, options):
        self.name, self.keyed, self.options = name, keyed, options
        self.kb = os.path.join(folder, name)
        self.session = f'probe-{secrets.token_hex(4)}'
        self.turns, self.rows, self.last = 0, [], None
        os.makedirs(os.path.join(self.kb, 'inventory', 'assets'))
        subprocess.run(['git', 'init', '-q'], cwd=self.kb, check=True)

    def turn(self):
        recording = os.path.join(self.kb, '..', f'{self.name}-{self.turns}.jsonl')
        env = dict(os.environ)
        for name in ('OPENAI_API_KEY', 'OPENAI_BASE_URL', 'WRITFOLD_CACHE_KEY'):
            env.pop(name, None)
        if self.keyed:
            env['WRITFOLD_CACHE_KEY'] = '1'
        if self.options.dry_base:
            env.update(OPENAI_BASE_URL=self.options.dry_base, OPENAI_API_KEY='sk-dry-run-not-a-key')
        how = ['--session' if self.turns == 0 else '--resume', self.session]
        command = [self.options.agent, '--kb', self.kb, *how, '--model', 'openai',
                   '--mode', 'confirm', '--no-instructions', '--record', recording,
                   '--prompt', filler() if self.turns == 0 else ASK]
        if self.options.model_id:
            command += ['--model-id', self.options.model_id]
        began = time.monotonic()
        gap = None if self.last is None else round(began - self.last)
        self.last = began
        done = subprocess.run(command, cwd=self.kb, env=env, capture_output=True,
                              text=True, timeout=600)
        got = counts(recording) if os.path.exists(recording) else []
        if done.returncode or not got:
            why = (done.stderr.strip().splitlines() or ['no response'])[-1][:200]
            sys.exit(f'{self.name}, turn {self.turns + 1}: exit {done.returncode}: {why}')
        for one in got:
            counted = self.turns >= WARMUP
            self.rows.append((counted, *one))
            read, cached, written, out = one
            print(f'{self.name:6} turn {self.turns + 1:2}{"" if counted else " (warm-up)":10} '
                  f'after {gap if gap is not None else "-":>4} s  input {read}  cached {cached}  '
                  f'written {written}  output {out}', flush=True)
        self.turns += 1

    def total(self):
        rows = [row for row in self.rows if row[0]]
        read = sum(row[1] or 0 for row in rows)
        cached = sum(row[2] or 0 for row in rows)
        hits = sum(1 for row in rows if (row[2] or 0) * 2 >= (row[1] or 1))
        print(f'{self.name:6} {len(rows)} requests  input {read}  cached {cached} '
              f'({100 * cached / max(read, 1):.1f}%)  at least half cached: {hits}')


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('agent', help='path of a built writfold-agent')
    parser.add_argument('--yes', action='store_true', help='send the requests')
    parser.add_argument('--turns', type=int, default=12, help='counted requests of each session')
    parser.add_argument('--gap', type=int, default=15, help='seconds before every request')
    parser.add_argument('--model-id', help="default: writfold's")
    parser.add_argument('--dry-base', help='a local stand-in for the provider; no sign-in')
    options = parser.parse_args()
    options.agent = os.path.abspath(options.agent)
    number = 2 * (options.turns + WARMUP)
    print(f'{number} requests, each beginning with about 20,000 to 30,000 tokens: about '
          f'{number * 25 // 1000}.{number * 25 % 1000 // 100} million input tokens if nothing '
          f'is cached, and a few thousand output tokens. About '
          f'{max(2, number * (options.gap + 5) // 60)} minutes.', flush=True)
    if not options.yes:
        print('Nothing was sent. Add --yes to send them.')
        return
    with tempfile.TemporaryDirectory(prefix='writfold-cache-probe-') as folder:
        arms = [Arm(name, keyed, folder, options) for name, keyed in ARMS]
        try:
            for _ in range(options.turns + WARMUP):
                for arm in arms:
                    time.sleep(options.gap)
                    arm.turn()
        finally:
            print('counted requests:')
            for arm in arms:
                arm.total()


main()
