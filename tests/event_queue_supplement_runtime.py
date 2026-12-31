# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Original C versus linked Rust loop/watcher contracts, without timing or UI."""
from pathlib import Path
import hashlib,json,re,subprocess,sys
from foundations_native import functions,original_source
from retired_allocator_prelude import link,rust_allocator
root=Path(__file__).resolve().parents[1];out=root/'build/event-queue-supplement/runtime';out.mkdir(parents=True,exist_ok=True)
original=original_source();current=root/'upstream/neovim/src/nvim'
for file,count in [('loop',14),('time',8),('signal',7)]:
 before=functions(original/f'event/{file}.c');after=functions(current/f'event/{file}.c')
 assert len(before)==count and before.keys()==after.keys()
 for name,entry in before.items():
  assert after[name][3].strip()==entry[3].strip(),name
# Reuse only the small allocation accounting prelude, not another driver's execution.
queue_driver=(root/'tests/event_multiqueue_compare.py').read_text()
prelude=queue_driver.split("program=r'''",1)[1].split('#include "SOURCE"',1)[0]
program=prelude+r'''
#include <signal.h>
#include <uv.h>
#include "nvim/log.h"
#include "nvim/os/time.h"
#include "nvim/reovim_event_runtime_defs.h"
uint64_t os_hrtime(void) {return uv_hrtime();}
bool logmsg(int level,const char *context,const char *func,int line,bool eol,const char *fmt,...) {return true;}
void log_uv_handles(void *loop) {}
#include "QUEUE_SOURCE"
#include "LOOP_SOURCE"
#include "TIME_SOURCE"
#include "SIGNAL_SOURCE"
static size_t records,calls,time_calls,signal_calls,closed;
static uint64_t digest=1469598103934665603ULL;
static void record(uint64_t value) {digest=(digest^value)*1099511628211ULL;records++;}
static void handler(void **argv) {calls++;record((uintptr_t)argv[0]);}
static void time_callback(TimeWatcher *w,void *data) {time_calls++;record((uintptr_t)data);}
static void signal_callback(SignalWatcher *w,int number,void *data) {signal_calls++;record(number);record((uintptr_t)data);}
static void time_closed(TimeWatcher *w,void *data) {closed++;record((uintptr_t)data);}
static void signal_closed(SignalWatcher *w,void *data) {closed++;record((uintptr_t)data);}
int main(void) {
 for(unsigned round=0;round<64;round++) {
  Loop loop={0};loop_init(&loop,NULL);
  assert(loop.uv.data==&loop && !loop.closing && !loop.recursive);
  for(unsigned i=0;i<8;i++)loop_schedule_fast(&loop,event_create(handler,(void *)(uintptr_t)(i+1)));
  loop_schedule_deferred(&loop,event_create(handler,(void *)99));
  record(loop_size(&loop));assert(loop_size(&loop)==9);
  size_t n=calls;assert(!loop_poll_events(&loop,0));assert(calls==n+8);
  assert(loop_size(&loop)==0 && !multiqueue_empty(loop.events));
  multiqueue_process_events(loop.events);assert(calls==n+9);record(calls);
  loop_schedule_fast(&loop,event_create(handler,(void *)100));loop_purge(&loop);
  assert(loop_size(&loop)==0);loop_poll_events(&loop,0);assert(calls==n+9);
  TimeWatcher timer={0};time_watcher_init(&loop,&timer,(void *)1);
  assert(!timer.blockable && timer.events==loop.fast_events && timer.uv.data==&timer);
  time_watcher_start(&timer,time_callback,60000,0);time_watcher_stop(&timer);
  time_watcher_cb(&timer.uv);timer.data=(void *)2;size_t nt=time_calls;
  multiqueue_process_events(loop.fast_events);assert(time_calls==nt+1);
  timer.blockable=true;time_watcher_cb(&timer.uv);time_watcher_cb(&timer.uv);
  multiqueue_process_events(loop.fast_events);assert(time_calls==nt+2);
  timer.blockable=false;timer.events=NULL;time_watcher_cb(&timer.uv);assert(time_calls==nt+3);
  timer.events=loop.fast_events;
  size_t nc=closed;time_watcher_close(&timer,time_closed);
  // uv close callbacks queue time closure rather than executing it immediately.
  uv_run(&loop.uv,UV_RUN_NOWAIT);assert(closed==nc);
  timer.data=(void *)3;multiqueue_process_events(loop.fast_events);assert(closed==nc+1);
  SignalWatcher signal={0};signal_watcher_init(&loop,&signal,(void *)4);
  assert(signal.cb==NULL && signal.events==loop.fast_events);
  signal_watcher_start(&signal,signal_callback,SIGUSR1);signal_watcher_stop(&signal);
  signal.uv.signum=SIGUSR1;size_t ns=signal_calls;signal_watcher_cb(&signal.uv,SIGUSR1);
  signal.uv.signum=SIGUSR2;signal.data=(void *)5;
  multiqueue_process_events(loop.fast_events);assert(signal_calls==ns+1);
  signal.events=NULL;signal_watcher_cb(&signal.uv,SIGUSR1);assert(signal_calls==ns+2);
  signal.events=loop.fast_events;nc=closed;signal_watcher_close(&signal,signal_closed);
  uv_run(&loop.uv,UV_RUN_NOWAIT);assert(closed==nc+1);
  // Positive poll expiry returns true; this is a functional assertion, not a duration measurement.
  assert(loop_poll_events(&loop,1));assert(!loop.recursive);
  assert(loop_close(&loop,round%2));assert(loop.closing);
  assert(allocated_count==freed_count);record(allocated_count==freed_count);
 }
 printf("%zu %zu %zu %zu %zu %zu %zu %llu\n",records,calls,time_calls,signal_calls,closed,allocated_count,freed_count,(unsigned long long)digest);
}
'''
fields=re.findall(r'^    pub (\w+):', (root/'crates/core/src/event/runtime.rs').read_text(),re.M)
if fields:
 layout=['sizeof(ReovimEventRuntimeHost)','_Alignof(ReovimEventRuntimeHost)']+[f'offsetof(ReovimEventRuntimeHost,{f})'for f in fields]
 program=rust_allocator(program.replace('HOST_LAYOUT',','.join(layout)))
else:
 layout=[]
 program=rust_allocator(re.sub(r'#ifdef REOVIM_RUST_CORE\n.*?#endif\n', '', program, flags=re.S))
flags=['cc','-std=gnu11','-O1','-g','-fsanitize=address,undefined','-I/opt/homebrew/include']+['-I'+str(root/p)for p in ['build/reovim/src/nvim/auto','build/reovim/include','build/reovim/cmake.config','upstream/neovim/src','tests/retired_headers']]
archive=root/'build/reovim/rust/release/libreovim_core.a';results={}
for name,source in [('original_c',original),('first_stage',current)]:
 text=program
 for marker,file in [('QUEUE','multiqueue'),('LOOP','loop'),('TIME','time'),('SIGNAL','signal')]:
  path=source/f'event/{file}.c'
  if file=='multiqueue' and name=='first_stage':
   body=re.sub(r'\n(?:MultiQueue \*|Event |void |bool |size_t )(?:multiqueue_\w+|event_create_oneshot)\(.*?\n\}\n','\n',path.read_text(),flags=re.S)
   text=text.replace(f'#include "{marker}_SOURCE"',body)
  elif file=='loop' and name=='first_stage':
   body=path.read_text().split('\n#include "event/loop.c.generated.h"\n',1)[0]
   text=text.replace(f'#include "{marker}_SOURCE"',body)
  elif file in ('time','signal'):
   body=path.read_text();header=(root/f'build/reovim/src/nvim/auto/event/{file}.c.generated.h').read_text()
   body=body.replace(f'#include "event/{file}.c.generated.h"',header)
   body=re.sub(r'(?<!->)\bclose_cb\b',file+'_close_callback_fixture',body)
   if name=='first_stage':
    # Public watcher entry points are exported directly by libreovim_core.a;
    # keep only the static callback fixtures from the retired C source.
    body=re.sub(r'\nvoid (?:time|signal)_watcher_\w+\([^;]*?\{.*?\n\}\n','\n',body,flags=re.S)
   text=text.replace(f'#include "{marker}_SOURCE"',body)
  else:text=text.replace(marker+'_SOURCE',str(path))
 c=out/(name+'.c');binary=out/name;c.write_text(text)
 extra=['-DREOVIM_RUST_CORE',str(archive),'-lluajit-5.1']if name=='first_stage'else[]
 cmd=flags+[str(c),*extra,'-L/opt/homebrew/lib','-luv',*(['-Wl,-dead_strip']if sys.platform=='darwin'else[]),'-o',str(binary)]
 if name=='first_stage':link(cmd,out/'link_stubs.c')
 else:subprocess.run(cmd,check=True)
 p=subprocess.run([str(binary)],capture_output=True,text=True,check=True);results[name]=p.stdout.strip();print(name,p.stdout.strip(),flush=True)
assert [results['original_c'].split()[i]for i in (0,1,2,3,4,7)]==[results['first_stage'].split()[i]for i in (0,1,2,3,4,7)],results
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
report={'results':results,'records':int(results['first_stage'].split()[0]),'abi_values':len(layout),'original_off_fallbacks':29,'driver_sha256':sha(Path(__file__)),'archive_sha256':sha(archive),'scope':'64 real libuv loop lifecycles with fast/deferred/purge dispatch, timer suppression/current callback data, signal current-number dispatch, queued timer versus direct signal closure and positive expiry. Native C driver ASAN/UBSAN; Rust archive not fully instrumented. No concurrency race, busy close timeout, recursion abort, OOM or E2E/performance proof.'}
(out/'report.json').write_text(json.dumps(report,indent=2)+'\n')
