#!/usr/bin/env python3
import os,json,subprocess,time,termios
from pathlib import Path
p=Path(os.environ['BENCH_LAUNCH_SPEC']);spec=json.loads(p.read_text());directory=p.parent
# Await the requested terminal size after the real GUI attaches.
started=time.monotonic();size=None
while time.monotonic()-started<10:
 size=termios.tcgetwinsize(0)
 if size==(40,120):break
 time.sleep(.01)
assert size==(40,120),size
(directory/'terminal-size.json').write_text(json.dumps(list(size)))
proc=subprocess.Popen(spec['command'],env=os.environ|spec['env'],cwd=spec['cwd'])
(directory/'inner-pid').write_text(str(proc.pid));_,status,usage=os.wait4(proc.pid,0);code=os.waitstatus_to_exitcode(status)
(directory/'usage.pending').write_text(json.dumps({'exit_code':code,'peak_rss_mib':usage.ru_maxrss/(1024*1024),'total_cpu_ms':(usage.ru_utime+usage.ru_stime)*1000}))
(directory/'usage.pending').replace(directory/'usage.json')
proc.returncode=code
