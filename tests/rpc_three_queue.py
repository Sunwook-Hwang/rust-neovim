# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Original/Rust intrusive queue contracts with allocation accounting; no timing/E2E."""
from pathlib import Path
import hashlib,json,re,subprocess,sys
from foundations_native import functions, original_source
from retired_allocator_prelude import link, rust_allocator
r=Path(__file__).resolve().parents[1];out=r/'build/rpc-three/contracts';out.mkdir(parents=True,exist_ok=True)
source=r/'upstream/neovim/src/nvim/event/multiqueue.c';original=original_source()/'event/multiqueue.c'
assert hashlib.sha256(original.read_bytes()).hexdigest()=='efbe4fb89e2572b5d30c829c4238505d24dafda711b54793578d1098bcf0ce8e'
before,after=functions(original),functions(source)
assert len(before)==18 and before.keys()==after.keys()
for name,entry in before.items():
 assert after[name][3].strip()==entry[3].strip(),name
program=r'''
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "nvim/reovim_allocation_defs.h"
#include "nvim/memory.h"
static size_t allocated_count,freed_count;
static void *allocate(size_t size) {void *p=malloc(size);assert(p);allocated_count++;return p;}
static void release(void *p) {if(p)freed_count++;free(p);}
void *xmalloc(size_t size) {return allocate(size);}
void xfree(void *p) {release(p);}
static bool trying,reported;
static int silent;
static void fail_exit(const char *message) {(void)message;abort();}
const ReovimAllocationHost reovim_allocation_host={.malloc=allocate,.calloc=calloc,.realloc=realloc,.free=release,.exit=fail_exit,.trying=&trying,.reported=&reported,.silent=&silent};
#include "SOURCE"
static uint64_t state=1,digest=1469598103934665603ULL;
static size_t records,callbacks,put_count;
static MultiQueue *pending;
static MultiQueue *moving_source,*moving_destination,*alternate_parent;
static int move_mode,armed;
static void record(uint64_t value) {digest=(digest^value)*1099511628211ULL;records++;}
static uint64_t random_value(void) {state=state*6364136223846793005ULL+1;return state>>32;}
static void handler(void **argv) {
 callbacks++;record((uintptr_t)argv[0]);
 // Processing may enqueue into the same queue, after its current node is removed.
 if(argv[1]) {assert(pending);multiqueue_put_event(pending,event_create(handler,argv[1]));}
 if(argv[2])multiqueue_process_events(argv[2]);
}
static void on_put(MultiQueue *queue,void *data) {
 assert(data==queue);put_count++;record(multiqueue_empty(queue));
 if(armed) {
  armed=0;
  if(move_mode==1) {Event e=multiqueue_get(moving_destination);record((uintptr_t)e.argv[0]);}
  if(move_mode==2) {multiqueue_purge_events(moving_source);record(multiqueue_size(moving_source));}
  if(move_mode==3) {multiqueue_put_event(moving_source,event_create(handler,(void *)909));}
  if(move_mode==4) {multiqueue_purge_events(moving_destination);multiqueue_replace_parent(moving_destination,alternate_parent);}
  if(move_mode==5) {multiqueue_purge_events(moving_source);multiqueue_replace_parent(moving_source,alternate_parent);}
  if(move_mode==6) {Event e=multiqueue_get(queue);record((uintptr_t)e.argv[0]);}
 }
}
static void observe(MultiQueue **queues,size_t count) {
 for(size_t i=0;i<count;i++) {record(multiqueue_empty(queues[i]));record(multiqueue_size(queues[i]));}
}
static void move_contracts(void) {
 for(int mode=0;mode<=6;mode++) for(int topology=0;topology<4;topology++) {
  MultiQueue *p=multiqueue_new(on_put,NULL),*q=multiqueue_new(on_put,NULL);p->data=p;q->data=q;
  MultiQueue *a=topology==2?multiqueue_new(NULL,NULL):multiqueue_new_child(p);
  MultiQueue *b=topology==3?multiqueue_new(NULL,NULL):multiqueue_new_child(topology==0?p:q);
  moving_source=a;moving_destination=b;alternate_parent=pending=q;
  multiqueue_put_event(p,event_create(handler,(void *)77));
  for(int i=1;i<=8;i++)multiqueue_put_event(a,event_create(handler,(void *)(uintptr_t)i));
  multiqueue_put_event(q,event_create(handler,(void *)88));
  move_mode=mode;armed=1;multiqueue_move_events(b,a);armed=0;
  MultiQueue *queues[]={p,q,a,b};observe(queues,4);
  multiqueue_process_events(p);multiqueue_process_events(q);multiqueue_process_events(a);multiqueue_process_events(b);
  observe(queues,4);multiqueue_free(a);multiqueue_free(b);multiqueue_free(p);multiqueue_free(q);
  assert(allocated_count==freed_count);
 }
}
static void mixed_contracts(void){
for(int mode=0;mode<=6;mode++)for(int child_dest=0;child_dest<2;child_dest++){
 MultiQueue *a=multiqueue_new(NULL,NULL),*c=multiqueue_new_child(a),*p=multiqueue_new(on_put,NULL),*q=multiqueue_new(on_put,NULL);p->data=p;q->data=q;
 MultiQueue *b=child_dest?multiqueue_new_child(p):multiqueue_new(NULL,NULL);pending=q;
 for(int i=0;i<16;i++)multiqueue_put_event(i%2?c:a,event_create(handler,(void*)(uintptr_t)(i+1)));
 moving_source=a;moving_destination=b;alternate_parent=q;move_mode=mode;armed=1;multiqueue_move_events(b,a);armed=0;
 MultiQueue *queues[]={a,c,p,q,b};observe(queues,5);multiqueue_process_events(b);multiqueue_process_events(p);multiqueue_process_events(q);multiqueue_process_events(a);multiqueue_process_events(c);observe(queues,5);
 multiqueue_free(c);multiqueue_free(a);multiqueue_free(b);multiqueue_free(p);multiqueue_free(q);assert(allocated_count==freed_count);
}}
int main(void) {
 move_contracts();mixed_contracts();
 for(unsigned seed=1;seed<=32;seed++) {
  state=seed;
  MultiQueue *root=multiqueue_new(on_put,NULL);root->data=root;
  MultiQueue *a=multiqueue_new_child(root),*b=multiqueue_new_child(root),*plain=multiqueue_new(NULL,NULL);
  MultiQueue *queues[]={root,a,b,plain};pending=plain;
  for(unsigned step=0;step<1024;step++) {
   unsigned op=(unsigned)(random_value()%8),index=(unsigned)(random_value()%4);
   MultiQueue *q=queues[index];
   if(op<3) multiqueue_put_event(q,event_create(handler,(void *)(uintptr_t)(step+1)));
   else if(op==3) {
    Event event=multiqueue_get(q);record(event.handler!=NULL);record((uintptr_t)event.argv[0]);
   } else if(op==4) multiqueue_purge_events(q);
   else if(op==5) multiqueue_process_events(q);
   else if(op==6) {
    // Moving parent links into their own child would make the source/destination overlap.
    unsigned target=(unsigned)(random_value()%4);
    if(target!=index && !(index==0 && (target==1 || target==2)))multiqueue_move_events(queues[target],q);
   } else {
    MultiQueueItem *item;
    if(!multiqueue_empty(q)) {item=multiqueue_node_data(QUEUE_HEAD(&q->headtail));Event event=multiqueueitem_get_event(item,false);record((uintptr_t)event.argv[0]);}
   }
   observe(queues,4);
  }
  // Arbitrary queue order must fire a multicast exactly once and free it at the last consume.
  multiqueue_purge_events(root);multiqueue_purge_events(a);multiqueue_purge_events(b);multiqueue_purge_events(plain);
  for(int count=1;count<=4;count++) {
   size_t before=callbacks;
   Event event=event_create_oneshot(event_create(handler,(void *)(uintptr_t)(100000+count)),count);
   for(int i=0;i<count;i++)multiqueue_put_event(queues[i],event);
   for(int i=count-1;i>=0;i--)multiqueue_process_events(queues[i]);
   assert(callbacks==before+1);record(callbacks);
  }
  // A NULL handler still releases multicast storage.
  Event nil=event_create_oneshot(event_create(NULL),2);
  multiqueue_put_event(a,nil);multiqueue_put_event(b,nil);
  multiqueue_process_events(root);
  // One-shot recursive consumption observes fired=true before callback entry.
  MultiQueue *recursive=multiqueue_new(NULL,NULL);
  Event twice=event_create_oneshot(event_create(handler,(void *)123,(void *)456,recursive),2);
  multiqueue_put_event(recursive,twice);multiqueue_put_event(recursive,twice);
  size_t before=callbacks;multiqueue_process_events(recursive);multiqueue_process_events(plain);
  assert(callbacks==before+2);multiqueue_free(recursive);
  // Replace only on an empty queue; do not alter the Native size bookkeeping convention.
  multiqueue_replace_parent(a,NULL);multiqueue_put_event(a,event_create(handler,(void *)999));
  multiqueue_process_events(a);multiqueue_replace_parent(a,root);
  // Free a populated child removes its corresponding parent links.
  multiqueue_put_event(a,event_create(handler,(void *)111));
  multiqueue_put_event(b,event_create(handler,(void *)222));
  multiqueue_free(a);multiqueue_free(b);multiqueue_free(plain);multiqueue_free(root);
  assert(allocated_count==freed_count);
 }
 printf("%zu %zu %zu %zu %zu %llu\n",records,callbacks,put_count,allocated_count,freed_count,(unsigned long long)digest);
#ifdef REOVIM_RUST_CORE
 extern size_t reovim_event_multiqueue_layout(size_t *,size_t);
 const size_t expected[]={sizeof(Event),_Alignof(Event),offsetof(Event,handler),offsetof(Event,argv),sizeof(QUEUE),_Alignof(QUEUE),offsetof(QUEUE,next),offsetof(QUEUE,prev),sizeof(MultiQueue),_Alignof(MultiQueue),offsetof(MultiQueue,parent),offsetof(MultiQueue,headtail),offsetof(MultiQueue,on_put),offsetof(MultiQueue,data),offsetof(MultiQueue,size),sizeof(MultiQueueItem),_Alignof(MultiQueueItem),offsetof(MultiQueueItem,data),offsetof(MultiQueueItem,link),offsetof(MultiQueueItem,node),sizeof(MulticastEvent),_Alignof(MulticastEvent),offsetof(MulticastEvent,event),offsetof(MulticastEvent,fired),offsetof(MulticastEvent,refcount),offsetof(MulticastEvent,allocation)};
 size_t actual[sizeof(expected)/sizeof(*expected)];assert(reovim_event_multiqueue_layout(actual,sizeof(actual)/sizeof(*actual))==sizeof(actual)/sizeof(*actual));assert(memcmp(actual,expected,sizeof(actual))==0);
#endif
}
'''
flags=['cc','-std=gnu11','-O1','-g','-fsanitize=address,undefined','-I/opt/homebrew/include']+['-I'+str(r/p)for p in ['build/reovim/src/nvim/auto','build/reovim/include','build/reovim/cmake.config','upstream/neovim/src', 'tests/retired_headers']]
archive=r/'build/reovim/rust/release/libreovim_core.a';results={}
for name,path in [('original_c',original),('first_stage',source)]:
 c=out/(name+'.c');binary=out/name
 if name=='first_stage':
  body=path.read_text().replace('  int refcount;\n','  int refcount;\n#ifdef REOVIM_RUST_CORE\n  const ReovimAllocationHost *allocation;\n#endif\n',1)
  body=re.sub(
   r'\n(?:MultiQueue \*|Event |void |bool |size_t )(?:multiqueue_\w+|event_create_oneshot)\(.*?\n\}\n',
   '\n',
   body,
   flags=re.S,
  )
  c.write_text(rust_allocator(program.replace('#include "SOURCE"',body)))
 else:
  c.write_text(rust_allocator(program.replace('SOURCE',str(path))))
 extra=['-DREOVIM_RUST_CORE',str(archive),'-L/opt/homebrew/lib','-lluajit-5.1'] if name=='first_stage' else []
 link(flags+[str(c),*extra,*(['-Wl,-dead_strip']if sys.platform=='darwin'else[]),'-o',str(binary)],out/(name+'_stubs.c'))
 p=subprocess.run([str(binary)],capture_output=True,text=True,check=True);results[name]=p.stdout.strip();print(name,p.stdout.strip(),flush=True)
assert [results['original_c'].split()[i] for i in (0,1,2,5)] == [results['first_stage'].split()[i] for i in (0,1,2,5)],results
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
report={'results':results,'records':int(results['first_stage'].split()[0]),'abi_values':26,'original_off_fallbacks':18,'original_provenance':'Pinned SHA verified after reverse patch reconstruction in an isolated Native source copy','driver_sha256':sha(Path(__file__)),'original_source_sha256':sha(original),'current_source_sha256':sha(source),'archive_sha256':sha(archive),'binary_sha256':{n:sha(out/n)for n in results},'scope':'Actual original C and linked Rust kernels; randomized parent/child/standalone queues, peek/pop/process/purge/move, parent replacement, child destruction, one-shot duplicate/null handlers, callback-generated events, allocation/free balance. Native drivers use ASAN/UBSAN; Rust Release archive is not fully sanitizer-instrumented. Cross-parent and root/child moves with reentrant on_put consuming destination or root, draining source, appending source, and replacing empty parents; no actual libuv threads or destroying the queues themselves during move; synchronization remains external. No performance/E2E.'}
(out/'report.json').write_text(json.dumps(report,indent=2)+'\n')
