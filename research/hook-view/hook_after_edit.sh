#!/bin/bash
# hook_after_edit.sh LABEL FILE [ZZ_LENS=hash|parse] : run in the KB; the guard hook after an append to FILE, 15 times.
W=${WRITFOLD:?the patched writfold binary}; EV=${EVENT:?a PreToolUse event file}
label=$1; f=$2; [ -n "$3" ] && export "$3"; export EV
python3 -I - "$label" "$f" $W kb hook pre-tool-use <<'PY'
import os, sys, time, statistics, subprocess
label, f, cmd = sys.argv[1], sys.argv[2], sys.argv[3:]
ev=os.environ['EV']
walls=[]; cpus=[]
for i in range(16):
    with open(f,'a') as h: h.write('added %d %08x\n' % (i, i*2654435761 % 2**32))
    r0=os.times(); t0=time.perf_counter()
    p=subprocess.run(cmd, stdin=open(ev), stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    t1=time.perf_counter(); r1=os.times()
    if i==0: continue
    walls.append((t1-t0)*1e3); cpus.append((r1.children_user+r1.children_system-r0.children_user-r0.children_system)*1e3)
walls.sort()
print('%-52s min %7.1f med %7.1f max %7.1f ms | cpu %6.1f | exit %d %s' % (label, walls[0], statistics.median(walls), walls[-1], statistics.mean(cpus), p.returncode, p.stdout.decode()[:80].strip()))
PY
