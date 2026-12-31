local ffi=require('ffi')
ffi.cdef[[
typedef struct {int line;int col;} SPos;
typedef struct {void *prog;char *start[10];char *endp[10];int col;bool ic;} SSingle;
typedef struct {void *prog;SPos start[10];SPos endp[10];int col;int ic;int maxcol;} SMulti;
typedef struct {int sl;int el;int sc;int ec;} SMP;
typedef struct {char *s;char *e;} SLP;
typedef struct {int used;union {SMP multi[10];SLP single[10];} pos;int col;} SSub;
typedef struct {SSub normal;SSub syntax;} SSubs;
typedef struct SState {int c;struct SState *out;struct SState *out1;int id;int last[2];int val;} SState;
typedef union {char *ptr;SPos pos;} SLocation;
typedef struct {int result;SState *state;SSubs subs;SLocation endp;} SPim;
typedef struct {SState *state;int count;SPim pim;SSubs subs;} SThread;
typedef struct {SThread *threads;int n;int len;int id;int has_pim;} SList;
void *vim_regcomp(const char *,int);void vim_regfree(void *);
bool vim_regexec(SSingle *,const char *,int);
int vim_regexec_multi(SMulti *,void *,void *,int,int,void *,int *);
extern void *curwin;extern void *curbuf;
extern const unsigned char reovim_regex_host[1];
bool reovim_has_state_with_pos(SList *,SState *,SSubs *,SPim *,const void *);
void *_dyld_get_image_header(unsigned int);
]]
assert(ffi.sizeof('SThread')==744 and ffi.sizeof('SState')==40 and ffi.sizeof('SSub')==176 and ffi.sizeof('SList')==24)
local cmp
if vim.env.SEARCH_VARIANT=='C'then
 local header=ffi.cast('uintptr_t',ffi.C._dyld_get_image_header(0));local fn=ffi.cast('bool (*)(SList *,SState *,SSubs *,SPim *)',header+assert(tonumber(vim.env.SEARCH_C_OFFSET)))
 cmp=function(l,s,c,p)return fn(l,s,c,p)end
else cmp=function(l,s,c,p)return ffi.C.reovim_has_state_with_pos(l,s,c,p,ffi.C.reovim_regex_host)end end
vim.o.regexpengine=2;vim.o.swapfile=false
local text=ffi.new('char[8]','aaaaaaa');local rows={};local loops=tonumber(vim.env.SEARCH_ITERATIONS)or 20000
for _,multi in ipairs({false,true})do for _,backref in ipairs({false,true})do
 vim.api.nvim_buf_set_lines(0,0,-1,false,{'aaaaaaa'});local m=ffi.new(multi and'SMulti[1]'or'SSingle[1]');m[0].prog=ffi.C.vim_regcomp(backref and[[\(a\)\1]]or[[\(a\)]],multi and 1 or 3);assert(m[0].prog~=nil)
 if multi then assert(ffi.C.vim_regexec_multi(m,ffi.C.curwin,ffi.C.curbuf,1,0,nil,nil)>0)else assert(ffi.C.vim_regexec(m,text,0))end
 for _,size in ipairs({0,1,4,16,64})do for _,used in ipairs({1,10})do
  for _,kind in ipairs({'first','last','miss','capture_miss','pim_match','pim_miss'})do
   local states=ffi.new('SState[?]',math.max(size,1));local threads=ffi.new('SThread[?]',math.max(size,1));local query=ffi.new('SState[1]');query[0].id=500;local subs=ffi.new('SSubs[1]');subs[0].normal.used=used
   local l=ffi.new('SList[1]');l[0].n=size;l[0].len=size;l[0].threads=threads;local pim=ffi.new('SPim[1]');pim[0].state=query;pim[0].result=1
   if multi then pim[0].endp.pos.line=1;pim[0].endp.pos.col=3 else pim[0].endp.ptr=text+3 end
   for i=0,used-1 do
    if multi then local x=subs[0].normal.pos.multi[i];x.sl=1;x.el=1;x.sc=i;x.ec=i+1 else local x=subs[0].normal.pos.single[i];x.s=text;x.e=text+1 end
   end
   for i=0,size-1 do
    states[i].id=i+1;threads[i].state=states+i;threads[i].subs.normal=subs[0].normal
    if kind=='capture_miss' then states[i].id=500;if multi then threads[i].subs.normal.pos.multi[used-1].sc=99 else threads[i].subs.normal.pos.single[used-1].s=text+2 end end
   end
   if size>0 and kind~='miss'and kind~='capture_miss'then
    local idx=kind=='first'and 0 or size-1;states[idx].id=500
    if kind=='pim_match'or kind=='pim_miss'then
     threads[idx].pim=pim[0]
     -- Same state id with a distinct state pointer must still compare equal.
     threads[idx].pim.state=states+idx
     if kind=='pim_miss'then if multi then threads[idx].pim.endp.pos.col=4 else threads[idx].pim.endp.ptr=text+4 end end
    end
   end
   local pp=(kind=='pim_match'or kind=='pim_miss')and pim or nil;local expected=size>0 and kind~='miss'and kind~='capture_miss'and kind~='pim_miss'
   assert(cmp(l,query,subs,pp)==expected,kind)
   local count=0;for _=1,1000 do cmp(l,query,subs,pp)end;local begin=vim.uv.hrtime();for _=1,loops do if cmp(l,query,subs,pp)then count=count+1 end end
   assert(count==(expected and loops or 0));rows[#rows+1]={multi=multi,backref=backref,size=size,used=used,case=kind,result=expected,ns=(vim.uv.hrtime()-begin)/loops}
  end
 end end
 -- Empty list preserves no state/subs/Pim dereference.
 local empty=ffi.new('SList[1]');assert(not cmp(empty,nil,nil,nil))
 ffi.C.vim_regfree(m[0].prog)
end end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
