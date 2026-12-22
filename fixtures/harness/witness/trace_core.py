"""Optional Linux syscall witness for standalone.py (#450), synthetic trees only."""
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

FILTER = '%network,execve,execveat,io_uring_setup,io_uring_register,io_uring_enter'


def observe(tracer, args, cwd, env, data=None):
    # Separate per-task files avoid interleaved unfinished/resumed syscall lines.
    program = shutil.which(args[0], path=env['PATH'])
    if not program:
        raise RuntimeError('missing trace subject')
    with tempfile.TemporaryDirectory(prefix='syscalls-') as tmp:
        base = Path(tmp) / 'task'
        command = [tracer, '-ff', '-q', '-s', '512', '-e', 'signal=none',
                   '-e', 'trace=' + FILTER, '-o', base, '--', program, *args[1:]]
        result = subprocess.run(command, cwd=cwd, env=env, input=data, timeout=180,
                                check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        if result.stderr:
            raise RuntimeError(('unexpected trace diagnostics', result.stderr[:300]))
        launches, calls = [], []
        for path in Path(tmp).glob('task.*'):
            rows = path.read_bytes().splitlines()
            if not rows or not re.fullmatch(rb'\+\+\+ exited with \d+ \+\+\+', rows[-1]):
                raise RuntimeError(('incomplete task trace', path.name))
            for line in rows[:-1]:
                if line.startswith((b'execve(', b'execveat(')):
                    if line.endswith(b'= 0'):
                        launches.append(line)
                else:
                    calls.append(line.split(b'(', 1)[0])
        if not any(line.startswith(f'execve("{program}",'.encode()) for line in launches):
            raise RuntimeError('did not witness subject exec')
        return result.stdout, len(launches), calls


def calibrate(tracer, cwd, env):
    if {p.name for p in Path('/sys/class/net').iterdir()} != {'lo'}:
        raise RuntimeError('run in the network-disabled unit service')
    # A successful child deliberately opens a socket. No connect, bind or send.
    # A detector tracing only the parent, or testing exit status, must fail.
    child = 'import socket; socket.socket(socket.AF_INET, socket.SOCK_STREAM).close()'
    parent = f'import subprocess; subprocess.check_call(["/usr/bin/python3", "-Ic", {child!r}])'
    _, launches, calls = observe(tracer, ['/usr/bin/python3', '-Ic', parent], cwd, env)
    if launches != 2 or calls != [b'socket']:
        raise RuntimeError(('missed child socket plant', launches, calls))
    print('caught child socket plant, following descendants', flush=True)


def checked(tracer, args, cwd, env, data):
    output, launches, calls = observe(tracer, args, cwd, env, data)
    if calls:
        raise RuntimeError(('unexpected network, io_uring or unrecognized trace', args[:3], calls))
    print('traced', ' '.join(args[:3]), 'successful execs:', launches,
          'network/io_uring calls: 0', flush=True)
    return output
