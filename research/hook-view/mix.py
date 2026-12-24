#!/usr/bin/env python3
# mix.py LABEL SECONDS WRITERS HOOKS [lens] (env WRITFOLD, KB, EVENT): writers append to their own 650 KB hex file and run `kb brief`;
# hook loops ask the guard about a Bash call. Prints the hooks' latency distribution.
import os, sys, time, random, subprocess, threading, statistics
W=os.environ['WRITFOLD']; kb=os.environ['KB']; ev=os.environ['EVENT']
label, secs, nw, nh = sys.argv[1], float(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
lens = len(sys.argv) > 5
env = dict(os.environ); henv = dict(env, ZZ_LENS='parse') if lens else env
os.chdir(kb); random.seed(11)
for w in range(nw):
    out=[]; size=0
    while size<650_000:
        line=' '.join('%08x'%random.getrandbits(32) for _ in range(8)); out.append(line); size+=len(line)+1
    open('proj00/notes/zz-mix-%d.md'%w,'w').write('# hex\n\n'+'\n'.join(out)+'\n')
subprocess.run([W,'kb','brief'],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
stop=time.time()+secs; lat=[]; wl=[]; lock=threading.Lock(); outs={}
def writer(w):
    i=0
    while time.time()<stop:
        with open('proj00/notes/zz-mix-%d.md'%w,'a') as h: h.write('added %d %08x\n'%(i,random.getrandbits(32)))
        t0=time.perf_counter(); p=subprocess.run([W,'kb','brief'],env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT); t1=time.perf_counter()
        tail=p.stdout.decode(errors='replace').strip().splitlines()[-1:] or ['']
        k='behind' if 'index=behind' in tail[0] else ('refreshed' if 'index=refreshed' in tail[0] else ('fresh' if 'index=fresh' in tail[0] else 'other'))
        with lock: wl.append((t1-t0)*1e3); outs[k]=outs.get(k,0)+1
        i+=1; time.sleep(0.05)
def hook():
    while time.time()<stop:
        t0=time.perf_counter(); p=subprocess.run([W,'kb','hook','pre-tool-use'],env=henv,stdin=open(ev),stdout=subprocess.PIPE,stderr=subprocess.STDOUT); t1=time.perf_counter()
        with lock: lat.append((t1-t0)*1e3)
        time.sleep(0.02)
ts=[threading.Thread(target=writer,args=(w,)) for w in range(nw)]+[threading.Thread(target=hook) for _ in range(nh)]
[t.start() for t in ts]; [t.join() for t in ts]
lat.sort(); wl.sort()
q=lambda a,p: a[min(len(a)-1,int(len(a)*p))]
print('%-28s hooks n=%4d med %7.1f p90 %7.1f p99 %7.1f max %7.1f ms | over 100 ms: %4.1f%% over 500 ms: %4.1f%% | writers n=%3d med %6.0f max %6.0f ms %s' % (
 label,len(lat),statistics.median(lat),q(lat,.9),q(lat,.99),lat[-1],100*sum(x>100 for x in lat)/len(lat),100*sum(x>500 for x in lat)/len(lat),len(wl),statistics.median(wl),wl[-1],outs))
subprocess.run(['git','clean','-fdq'],env=env); subprocess.run([W,'kb','brief'],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
