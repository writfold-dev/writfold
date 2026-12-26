#!/usr/bin/env python3
"""Does the provider cache anything of a live session's requests (#990)?

    python3 -I scripts/cache_probe.py target/release/writfold-agent [--yes]

Two live sessions in tmux, one after the other, each one process that is
asked five short things: at most 10 requests. `now` sends what Writfold
sends; `head` sends the instructions as the first developer item with an
explicit cache breakpoint, and states the implicit mode and its lifetime.
Both ask the provider why a request did not reuse the response before it.
The provider is reached with the stored sign-in (OPENAI_API_KEY and
OPENAI_BASE_URL are unset): the program reads it, this script reads no
sign-in file. Each session works in a temporary folder of its own, without
instruction files, and its recording is deleted with the folder. Only
counts and settings from the responses are printed. Without --yes it says
what it would use and stops.
"""
import argparse
import json
import os
import secrets
import shlex
import subprocess
import sys
import tempfile
import time

# The first turn's words: about 17,000 tokens or more, so that a request
# begins with well over what a cache needs.
FILLER_LINES = 1100
ARMS = (('now', 'diagnose'), ('head', 'head,diagnose'))
ASK = 'Reply with the one word ok. Use no tool.'
SOCKET = f'writfold-cache-probe-{os.getpid()}'
SCREEN = '/tmp/writfold-cache-probe-screen.txt'


def filler():
    """Lines no other run has, so neither session reads another's cache."""
    mark = secrets.token_hex(8)
    lines = [f'row {mark} {n}: {secrets.token_hex(6)} is noted and needs no answer.'
             for n in range(FILLER_LINES)]
    return ASK + '\nThe rows below are padding.\n' + '\n'.join(lines)


def tmux(*words, check=True):
    return subprocess.run(['tmux', '-L', SOCKET, *words], check=check,
                          capture_output=True, text=True).stdout


def responses(recording):
    """The terminal event of every response in a recording, or its error."""
    out = []
    if not os.path.exists(recording):
        return out
    with open(recording, encoding='utf-8') as lines:
        for line in lines:
            if not line.endswith('\n'):
                break
            exchange = json.loads(line)
            done = None
            for frame in exchange['response'].splitlines():
                if frame.startswith('data: {'):
                    event = json.loads(frame[6:])
                    if event.get('type') in ('response.completed', 'response.incomplete',
                                             'response.failed'):
                        done = event
            out.append(done['response'] if done else
                       {'error': exchange.get('error') or 'no terminal event'})
    return out


def show(arm, turn, response):
    usage = response.get('usage') or {}
    parts = usage.get('input_tokens_details') or {}
    options = response.get('prompt_cache_options') or {}
    why = response.get('prompt_cache_diagnostics') or {}
    said = ' '.join(f'{name} {why[name]}' for name in
                    ('type', 'reason', 'comparison_reusable_tokens', 'cache_missed_tokens')
                    if name in why)
    print(f'{arm:5} request {turn}  input {usage.get("input_tokens")}  '
          f'cached {parts.get("cached_tokens")}  written {parts.get("cache_write_tokens")}  '
          f'output {usage.get("output_tokens")}  | mode {options.get("mode")} '
          f'ttl {options.get("ttl")}  context {(response.get("reasoning") or {}).get("context")}  '
          f'tier {response.get("service_tier")}  | {said or "no diagnosis"}', flush=True)


def session(name, switch, folder, options):
    kb = os.path.join(folder, name)
    os.makedirs(os.path.join(kb, 'inventory', 'assets'))
    subprocess.run(['git', 'init', '-q'], cwd=kb, check=True)
    recording = os.path.join(folder, f'{name}.jsonl')
    command = [options.agent, '--kb', kb, '--model', 'openai', '--mode', 'confirm',
               '--no-instructions', '--record', recording]
    if options.model_id:
        command += ['--model-id', options.model_id]
    unset = ['-u', 'OPENAI_API_KEY', '-u', 'OPENAI_BASE_URL', '-u', 'WRITFOLD_CACHE_KEY']
    given = [f'WRITFOLD_CACHE_PROBE={switch}', 'WRITFOLD_SCREEN=inline']
    if options.dry_base:
        given += [f'OPENAI_BASE_URL={options.dry_base}', 'OPENAI_API_KEY=sk-dry-run-not-a-key']
    whole = shlex.join(['env', *unset, *given, *command])
    # The pane stays after the program ends, so its last words can be read.
    tmux('new-session', '-d', '-s', name, '-x', '120', '-y', '40', '-c', kb,
         f'{whole}; sleep 600')
    try:
        time.sleep(options.start)
        for turn in range(1, options.turns + 1):
            text = os.path.join(folder, 'say.txt')
            with open(text, 'w', encoding='utf-8') as out:
                out.write(filler() if turn == 1 else ASK)
            tmux('load-buffer', '-b', 'say', text)
            tmux('paste-buffer', '-p', '-b', 'say', '-t', name)
            time.sleep(1)
            tmux('send-keys', '-t', name, 'Enter')
            deadline = time.monotonic() + 240
            while len(responses(recording)) < turn:
                if time.monotonic() > deadline:
                    with open(SCREEN, 'w', encoding='utf-8') as out:
                        out.write(tmux('capture-pane', '-p', '-t', name, check=False))
                    print(f'{name}: no response to request {turn}; the screen is in {SCREEN}')
                    return
                time.sleep(0.5)
            got = responses(recording)[turn - 1]
            if 'error' in got and got['error']:
                print(f'{name}: request {turn} failed: {json.dumps(got["error"])[:300]}')
                return
            show(name, turn, got)
            time.sleep(options.gap)
    finally:
        tmux('kill-session', '-t', name, check=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('agent', help='path of a built writfold-agent')
    parser.add_argument('--yes', action='store_true', help='send the requests')
    parser.add_argument('--turns', type=int, default=5, help='requests of each session')
    parser.add_argument('--gap', type=int, default=20, help='seconds between requests')
    parser.add_argument('--start', type=int, default=8, help='seconds for a session to start')
    parser.add_argument('--model-id', help="default: writfold's")
    parser.add_argument('--arm', choices=[name for name, _ in ARMS], help='only this one')
    parser.add_argument('--no-diagnose', action='store_true',
                        help='do not ask for the miss diagnosis, if the route refuses it')
    parser.add_argument('--dry-base', help='a local stand-in for the provider; no sign-in')
    options = parser.parse_args()
    options.agent = os.path.abspath(options.agent)
    arms = [arm for arm in ARMS if options.arm in (None, arm[0])]
    number = len(arms) * options.turns
    print(f'{number} requests, each beginning with about 20,000 to 45,000 tokens: at most '
          f'about {number * 45 / 1000:.2f} million input tokens if nothing is cached, and a '
          f'few thousand output tokens. About {max(2, number * (options.gap + 8) // 60)} '
          'minutes.', flush=True)
    if not options.yes:
        print('Nothing was sent. Add --yes to send them.')
        return
    with tempfile.TemporaryDirectory(prefix='writfold-cache-probe-') as folder:
        try:
            for name, switch in arms:
                if options.no_diagnose:
                    switch = switch.replace(',diagnose', '').replace('diagnose', '')
                session(name, switch, folder, options)
        finally:
            tmux('kill-server', check=False)


if not sys.flags.interactive:
    main()
