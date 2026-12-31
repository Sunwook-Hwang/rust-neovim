# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Actual Native/Rust MessagePack packer contracts; no timing or editor E2E."""
from pathlib import Path
import hashlib,json,re,subprocess,sys
from foundations_native import functions,original_source
from retired_allocator_prelude import link,rust_allocator
root=Path(__file__).resolve().parents[1];out=root/'build/rpc-containers/packer';out.mkdir(parents=True,exist_ok=True)
original=original_source();current=root/'upstream/neovim/src/nvim'
before=functions(original/'msgpack_rpc/packer.c');after=functions(current/'msgpack_rpc/packer.c');assert len(before)==16
for name,entry in before.items():assert after[name][3].strip()==entry[3].strip(),name
prelude=(root/'tests/event_multiqueue_compare.py').read_text().split("program=r'''",1)[1].split('#include "SOURCE"',1)[0]
prelude=prelude.replace('static bool trying,reported;','static bool trying,reported;\nstatic struct consumed_blk *reuse;static size_t reused,allocated;').replace('.silent=&silent}', '.silent=&silent,.reuse=&reuse,.reused=&reused,.allocated=&allocated}')
program=prelude+r'''
#include "nvim/api/private/helpers.h"
#include "nvim/reovim_packer_defs.h"
static size_t refs,records;static uint64_t digest=1469598103934665603ULL;
void *xrealloc(void *p,size_t n){void *q=realloc(p,n);assert(q);return q;}
void api_free_luaref(LuaRef ref){assert(ref>=0);refs++;}
#include "SOURCE"
static void record(uint64_t x){digest=(digest^x)*1099511628211ULL;records++;}
static void observe(PackerBuffer *b){String s=packer_take_string(b);record(s.size);for(size_t i=0;i<s.size;i++)record((uint8_t)s.data[i]);xfree(s.data);}
static void moved_flush(PackerBuffer *b){
 size_t cap=b->endptr-b->startptr,len=b->ptr-b->startptr;
 char *p=xmalloc(cap*2);memcpy(p,b->startptr,len);xfree(b->startptr);
 b->startptr=p;b->ptr=p+len;b->endptr=p+cap*2;b->anyint++;
}
static Object *mutating_object;
static void mutating_flush(PackerBuffer *b) {
 if(mutating_object){*mutating_object=INTEGER_OBJ(77);mutating_object=NULL;}
 moved_flush(b);
}
int main(void){
#ifdef REOVIM_RUST_CORE
 extern void (*REOVIM_RPC_PACKER_FREE_LUAREF_HOOK)(LuaRef);
 REOVIM_RPC_PACKER_FREE_LUAREF_HOOK=api_free_luaref;
#endif
 int64_t ints[]={INT64_MIN,-2147483649LL,-2147483648LL,-32769,-32768,-129,-128,-33,-32,-1,0,1,127,128,255,256,65535,65536,0xfffffff,0x10000000,INT64_MAX};
 for(size_t i=0;i<sizeof(ints)/sizeof(*ints);i++){PackerBuffer b=packer_string_buffer();mpack_integer(&b.ptr,ints[i]);observe(&b);}
 uint64_t nums[]={0,127,128,255,256,65535,65536,0xfffffff,0x10000000,UINT32_MAX,UINT64_MAX};
 for(size_t i=0;i<sizeof(nums)/sizeof(*nums);i++){PackerBuffer b=packer_string_buffer();mpack_uint64(&b.ptr,nums[i]);observe(&b);}
 uint64_t bits[]={0,0x8000000000000000ULL,0x3ff0000000000000ULL,0x7ff0000000000000ULL,0x7ff8000000000123ULL,0xfff0000000000000ULL};
 for(size_t i=0;i<sizeof(bits)/sizeof(*bits);i++){double d;memcpy(&d,&bits[i],8);PackerBuffer b=packer_string_buffer();mpack_float8(&b.ptr,d);observe(&b);b=packer_string_buffer();mpack_w8(&b.ptr,(char *)&bits[i]);observe(&b);}
 char payload[65536];for(size_t i=0;i<sizeof(payload);i++)payload[i]=(char)(i*17);
 size_t sizes[]={0,1,2,3,4,8,16,31,32,63,64,65,254,255,256,65534,65535,65536};
 for(size_t i=0;i<sizeof(sizes)/sizeof(*sizes);i++)for(int kind=0;kind<3;kind++){
  PackerBuffer b=packer_string_buffer();b.packer_flush=moved_flush;String s={.data=payload,.size=sizes[i]};
  if(kind==0)mpack_str(s,&b);else if(kind==1)mpack_bin(s,&b);else mpack_raw(s.data,s.size,&b);
  record(b.anyint);observe(&b);
 }
 int handles[]={-31,-1,0,127,128,255,256,65535,65536,INT32_MAX};
 for(int kind=kObjectTypeBuffer;kind<=kObjectTypeTabpage;kind++)for(size_t i=0;i<sizeof(handles)/sizeof(*handles);i++){PackerBuffer b=packer_string_buffer();mpack_handle(kind,handles[i],&b);observe(&b);}
 // Non-recursive deep multi-element arrays exercise inline stack and heap growth.
 Object nodes[129],pairs[128][2];nodes[128]=INTEGER_OBJ(42);
 for(int i=127;i>=0;i--){pairs[i][0]=nodes[i+1];pairs[i][1]=BOOLEAN_OBJ(i&1);nodes[i]=ARRAY_OBJ(((Array){.size=2,.capacity=2,.items=pairs[i]}));}
 PackerBuffer b=packer_string_buffer();mpack_object(&nodes[0],&b);observe(&b);
 b=packer_string_buffer();mpack_object(&nodes[120],&b);observe(&b);
 Object scalar[]={NIL,BOOLEAN_OBJ(true),INTEGER_OBJ(-123),FLOAT_OBJ(-0.0),STRING_OBJ(((String){.data=payload,.size=65})),LUAREF_OBJ(19),BUFFER_OBJ(123),WINDOW_OBJ(456),TABPAGE_OBJ(789)};
 KeyValuePair kv[2]={{.key={.data="first",.size=5},.value=ARRAY_OBJ(((Array){.size=9,.capacity=9,.items=scalar}))},{.key={.data="",.size=0},.value=DICT_OBJ(((Dict){0}))}};
 Object dict=DICT_OBJ(((Dict){.size=2,.capacity=2,.items=kv}));b=packer_string_buffer();mpack_object(&dict,&b);record(scalar[5].data.luaref==LUA_NOREF);observe(&b);
 scalar[5]=LUAREF_OBJ(20);b=packer_string_buffer();mpack_object_array((Array){.size=9,.capacity=9,.items=scalar},&b);observe(&b);
 for(size_t n=0;n<2;n++){b=packer_string_buffer();mpack_object_array((Array){.size=n,.capacity=n,.items=scalar},&b);observe(&b);}
 // Header-room threshold, direct inner entry and growth callback entry.
 b=packer_string_buffer();b.ptr+=47;mpack_check_buffer(&b);record(b.endptr-b.startptr);b.ptr++;mpack_check_buffer(&b);record(b.endptr-b.startptr);flush_string_buffer(&b);record(b.endptr-b.startptr);xfree(b.startptr);
 Object one=ARRAY_OBJ(((Array){.size=1,.capacity=1,.items=scalar}));b=packer_string_buffer();mpack_object_inner(&one,NULL,0,&b);observe(&b);
 // Root fast leaves and flush callbacks that change the current object.
 Object roots[]={NIL,BOOLEAN_OBJ(true),INTEGER_OBJ(-33),FLOAT_OBJ(-0.0),STRING_OBJ(((String){.data=payload,.size=4})),STRING_OBJ(((String){.data=payload,.size=65})),ARRAY_OBJ(((Array){0})),DICT_OBJ(((Dict){0})),BUFFER_OBJ(255)};
 for(size_t i=0;i<sizeof(roots)/sizeof(*roots);i++)for(int room=17;room<=64;room++)for(int mutation=0;mutation<2;mutation++){
  Object value=roots[i];b=packer_string_buffer();b.ptr=b.endptr-room;memset(b.startptr,0,b.ptr-b.startptr);b.packer_flush=mutating_flush;
  mutating_object=mutation?&value:NULL;mpack_object(&value,&b);mutating_object=NULL;record(value.type);record(b.anyint);observe(&b);
 }
 // Callback-free dictionary prefix and exact fallback checkpoints.
 for(int room=18;room<=64;room++)for(int len=0;len<6;len++){
  int lengths[]={0,4,31,32,254,255};
  KeyValuePair entries[3];for(int j=0;j<3;j++){entries[j].key=(String){.data=payload,.size=lengths[len]};entries[j].value=INTEGER_OBJ(j);}
  Object top=DICT_OBJ(((Dict){.size=3,.capacity=3,.items=entries}));
  b=packer_string_buffer();b.ptr=b.endptr-room;memset(b.startptr,0,b.ptr-b.startptr);b.packer_flush=mutating_flush;mutating_object=&entries[1].value;
  mpack_object(&top,&b);mutating_object=NULL;record(entries[1].value.data.integer);record(b.anyint);observe(&b);
 }
 // Mixed leaf batches preserve exact moving-flush and next-value mutation.
 char unicode_key[]={ (char)0xce,(char)0xbb,(char)0xcc,(char)0x81 };
 for(int room=18;room<=64;room++)for(int form=0;form<3;form++)for(int kind=0;kind<6;kind++){
  Object small[]={INTEGER_OBJ(42),BOOLEAN_OBJ(true),FLOAT_OBJ(-0.0)};
  Object leaves[]={STRING_OBJ(((String){.data=unicode_key,.size=4})),ARRAY_OBJ(((Array){0})),DICT_OBJ(((Dict){0})),BUFFER_OBJ(255),ARRAY_OBJ(((Array){.size=3,.capacity=3,.items=small})),STRING_OBJ(((String){.data=payload,.size=255}))};
  Object values[]={INTEGER_OBJ(1),leaves[kind],INTEGER_OBJ(2),leaves[kind],LUAREF_OBJ(51)};
  KeyValuePair entries[5];for(int j=0;j<5;j++){entries[j].key=(String){.data=unicode_key,.size=4};entries[j].value=values[j];}
  Object top=form==2?DICT_OBJ(((Dict){.size=5,.capacity=5,.items=entries})):ARRAY_OBJ(((Array){.size=5,.capacity=5,.items=values}));
  b=packer_string_buffer();b.ptr=b.endptr-room;memset(b.startptr,0,b.ptr-b.startptr);b.packer_flush=mutating_flush;mutating_object=form==2?&entries[2].value:&values[2];
  if(form==1)mpack_object_array(top.data.array,&b);else mpack_object(&top,&b);
  mutating_object=NULL;record(form==2?entries[2].value.data.integer:values[2].data.integer);record(form==2?entries[4].value.data.luaref==LUA_NOREF:values[4].data.luaref==LUA_NOREF);record(b.anyint);observe(&b);
 }
 // One scalar element at the exact header/check boundary, including callback change.
 for(int room=18;room<=24;room++){
  Object item=INTEGER_OBJ(1);Object top=ARRAY_OBJ(((Array){.size=1,.capacity=1,.items=&item}));b=packer_string_buffer();b.ptr=b.endptr-room;memset(b.startptr,0,b.ptr-b.startptr);b.packer_flush=mutating_flush;mutating_object=&item;mpack_object(&top,&b);mutating_object=NULL;record(item.data.integer);record(b.anyint);observe(&b);
 }
 // Initial flush can repair an array whose items are not readable yet.
 Object repaired=ARRAY_OBJ(((Array){.size=3,.capacity=3,.items=NULL}));b=packer_string_buffer();b.ptr=b.endptr-17;memset(b.startptr,0,b.ptr-b.startptr);b.packer_flush=mutating_flush;mutating_object=&repaired;mpack_object(&repaired,&b);mutating_object=NULL;record(repaired.type);observe(&b);
 // A scalar prefix followed by strings/containers/LuaRef falls back without
 // re-emitting its header or retaining state across callback mutation.
 for(int room=18;room<=64;room++)for(int form=0;form<2;form++){
  Object values[]={INTEGER_OBJ(1),BOOLEAN_OBJ(true),STRING_OBJ(((String){.data=payload,.size=65})),INTEGER_OBJ(2),ARRAY_OBJ(((Array){.size=1,.capacity=1,.items=scalar})),LUAREF_OBJ(30)};
  Object top=ARRAY_OBJ(((Array){.size=6,.capacity=6,.items=values}));
  b=packer_string_buffer();b.ptr=b.endptr-room;memset(b.startptr,0,b.ptr-b.startptr);b.packer_flush=mutating_flush;mutating_object=&values[3];
  if(form)mpack_object_array(top.data.array,&b);else mpack_object(&top,&b);
  mutating_object=NULL;record(values[3].data.integer);record(values[5].data.luaref==LUA_NOREF);record(b.anyint);observe(&b);
 }
 record(refs);assert(allocated_count==freed_count);
#ifdef REOVIM_RUST_CORE
 ABI_CHECK
#endif
 printf("common %zu %llu %zu %zu\n",records,(unsigned long long)digest,allocated_count,freed_count);
 // Extension bytes are emitted separately: Native ext8 is malformed.
 for(size_t i=0;i<sizeof(sizes)/sizeof(*sizes);i++){b=packer_string_buffer();mpack_ext(payload,sizes[i],-7,&b);String s=packer_take_string(&b);printf("ext %zu ",sizes[i]);for(size_t j=0;j<s.size;j++)printf("%02x",(uint8_t)s.data[j]);puts("");xfree(s.data);}
}
'''
layout=['sizeof(PackerBuffer)','_Alignof(PackerBuffer)']+[f'offsetof(PackerBuffer,{f})' for f in ['startptr','ptr','endptr','anydata','anyint','packer_flush']]
program=program.replace('ABI_CHECK','{extern size_t reovim_rpc_packer_layout(size_t *,size_t);const size_t expected[]={'+','.join(layout)+'};size_t actual[sizeof(expected)/sizeof(*expected)];assert(reovim_rpc_packer_layout(actual,sizeof(actual)/sizeof(*actual))==sizeof(actual)/sizeof(*actual));assert(!memcmp(actual,expected,sizeof(actual)));}')
flags=['cc','-std=gnu11','-O1','-g','-fsanitize=address,undefined','-I/opt/homebrew/include','-I/opt/homebrew/include/luajit-2.1']+['-I'+str(root/p)for p in ['build/reovim/src/nvim/auto','build/reovim/include','build/reovim/cmake.config','upstream/neovim/src', 'tests/retired_headers']]
archive=root/'build/reovim/rust/release/libreovim_core.a';results={}
for name,source in [('original_c',original),('first_stage',current)]:
 c=out/(name+'.c');binary=out/name
 if name=='first_stage':
  body=re.sub(r'\n(?:void |PackerBuffer |String )(?:mpack_\w+|packer_\w+)\(.*?\n\}\n','\n',(source/'msgpack_rpc/packer.c').read_text(),flags=re.S)
  c.write_text(rust_allocator(program.replace('#include "SOURCE"',body)))
 else:
  c.write_text(rust_allocator(program.replace('SOURCE',str(source/'msgpack_rpc/packer.c'))))
 extra=['-DREOVIM_RUST_CORE',str(archive),'-lluajit-5.1']if name=='first_stage'else[]
 link(flags+[str(c),*extra,'-L/opt/homebrew/lib','-lluajit-5.1','-Wl,-dead_strip','-o',str(binary)],out/(name+'_stubs.c'))
 p=subprocess.run([str(binary)],capture_output=True,text=True,timeout=30);assert p.returncode==0,(name,p.stderr);results[name]=p.stdout.splitlines();print(name,results[name][0],flush=True)
assert results['original_c'][0].split()[:3]==results['first_stage'][0].split()[:3]
for name in results:assert results[name][0].split()[3]==results[name][0].split()[4]
fixed=[]
for old,new in zip(results['original_c'][1:],results['first_stage'][1:],strict=True):
 _,length,data=new.split();n=int(length);wire=bytes.fromhex(data);payload=bytes((i*17)&255 for i in range(n))
 # Independent framing expectations include ext8 length and signed type.
 if n==1:header=bytes([0xd4])
 elif n==2:header=bytes([0xd5])
 elif n<=255:header=bytes([0xc7,n])
 elif n<65535:header=bytes([0xc8])+n.to_bytes(2,'big')
 else:header=bytes([0xc9])+n.to_bytes(4,'big')
 assert wire==header+bytes([249])+payload,n
 if n<=255 and n not in (1,2):assert bytes.fromhex(old.split()[2])==wire[:1]+wire[2:];fixed.append(n)
 else:assert old==new,n
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
report={'original_common':results['original_c'][0],'common':results['first_stage'][0],'extension_cases':len(results['first_stage'])-1,'ext8_corrected_lengths':fixed,'abi_values':len(layout),'original_off_fallbacks':16,'driver_sha256':sha(Path(__file__)),'archive_sha256':sha(archive),'scope':'Actual Native/Rust byte comparison, integer/float bit boundaries, string/bin/raw length boundaries, moving flush callbacks, handles, iterative array/dictionary traversal with inline/heap stack and LuaRef disposal. Independent ext8 framing expectations; malformed Native ext8 branch deliberately corrected. C driver ASAN/UBSAN; Rust archive not fully instrumented. No OOM/oversize abort matrix/concurrency/editor E2E/performance.'}
(out/'report.json').write_text(json.dumps(report,indent=2)+'\n')
