-- Direct production comparator in initialized full editors; no modeled C timer.
local ffi=require('ffi')
ffi.cdef[[
typedef struct {int lnum;int col;} EqPos;
typedef struct {void *prog;char *startp[10];char *endp[10];int col;bool ic;} EqSingle;
typedef struct {void *prog;EqPos startpos[10];EqPos endpos[10];int col;int ic;int maxcol;} EqMulti;
typedef struct {int start_lnum;int end_lnum;int start_col;int end_col;} EqMultiPos;
typedef struct {char *start;char *end;} EqLinePos;
typedef struct {int used;union {EqMultiPos multi[10];EqLinePos single[10];} positions;int col;} EqSub;
void *vim_regcomp(const char *,int);void vim_regfree(void *);
bool vim_regexec(EqSingle *,const char *,int);
int vim_regexec_multi(EqMulti *,void *,void *,int,int,void *,int *);
extern void *curwin;extern void *curbuf;
extern const unsigned char reovim_regex_host[1];
bool reovim_sub_equal(EqSub *,EqSub *,const void *);
void *_dyld_get_image_header(unsigned int);
]]
assert(ffi.sizeof('EqSub')==176 and ffi.offsetof('EqSub','positions')==8)
local cmp
if vim.env.EQUAL_VARIANT=='C' then
 local header=ffi.cast('uintptr_t',ffi.C._dyld_get_image_header(0))
 local fn=ffi.cast('bool (*)(EqSub *,EqSub *)',header+assert(tonumber(vim.env.EQUAL_C_OFFSET)))
 cmp=function(a,b)return fn(a,b)end
else cmp=function(a,b)return ffi.C.reovim_sub_equal(a,b,ffi.C.reovim_regex_host)end end
vim.o.regexpengine=2;vim.o.swapfile=false
local rows={};local records={};local text=ffi.new('char[8]','aaaaaaa');local loops=tonumber(vim.env.EQUAL_ITERATIONS)or 100000
for _,multi in ipairs({false,true})do
 for _,backref in ipairs({false,true})do
  vim.api.nvim_buf_set_lines(0,0,-1,false,{'aaaaaaa'})
  local m=ffi.new(multi and 'EqMulti[1]'or'EqSingle[1]')
  m[0].prog=ffi.C.vim_regcomp(backref and [[\(a\)\1]]or [[\(a\)]],multi and 1 or 3);assert(m[0].prog~=nil)
  -- A non-reentrant production execution leaves rex mode and backref initialized.
  if multi then assert(ffi.C.vim_regexec_multi(m,ffi.C.curwin,ffi.C.curbuf,1,0,nil,nil)>0)
  else assert(ffi.C.vim_regexec(m,text,0))end
  local function make(a_used,b_used,kind)
   local a,b=ffi.new('EqSub[1]'),ffi.new('EqSub[1]');a[0].used=a_used;b[0].used=b_used
   for i=0,9 do
    if multi then
     local x,y=a[0].positions.multi[i],b[0].positions.multi[i]
     x.start_lnum=-1;y.start_lnum=-1;x.end_lnum=-1;y.end_lnum=-1
     x.start_col=31;y.start_col=72;x.end_col=44;y.end_col=93
     if kind~='inactive' and i<math.min(a_used,b_used)then
      x.start_lnum=1;y.start_lnum=1;x.end_lnum=1;y.end_lnum=1;x.start_col=i;y.start_col=i;x.end_col=i+1;y.end_col=i+1
     end
    else
     local x,y=a[0].positions.single[i],b[0].positions.single[i]
     if kind~='inactive'and i<math.min(a_used,b_used)then x.start=text;y.start=text;x['end']=text+1;y['end']=text+1 end
    end
   end
   local idx=math.max(0,math.min(a_used,b_used)-1)
   if kind=='start_mismatch'and a_used>0 and b_used>0 then
    if multi then b[0].positions.multi[idx].start_col=99 else b[0].positions.single[idx].start=text+2 end
   elseif kind=='end_mismatch'and a_used>0 and b_used>0 then
    if multi then b[0].positions.multi[idx].end_col=99 else b[0].positions.single[idx]['end']=text+2 end
   elseif kind=='active_tail'and a_used~=b_used then
    local t=a_used>b_used and a or b;local j=math.min(a_used,b_used)
    if multi then t[0].positions.multi[j].start_lnum=1 else t[0].positions.single[j].start=text end
   end
   return a,b
  end
  for au=0,10 do for bu=0,10 do
   for _,kind in ipairs({'inactive','equal','start_mismatch','end_mismatch','active_tail'})do
    local a,b=make(au,bu,kind);local v=cmp(a,b);assert(v==cmp(b,a));assert(cmp(a,a))
    local expected=not((kind=='start_mismatch'and au>0 and bu>0)or(kind=='end_mismatch'and backref and au>0 and bu>0)or(kind=='active_tail'and au~=bu))
    assert(v==expected,kind..':'..au..':'..bu)
    records[#records+1]={multi=multi,backref=backref,a=au,b=bu,case=kind,result=v}
   end
  end end
  for _,used in ipairs({0,1,2,3,4,10})do
   for _,kind in ipairs({'equal','inactive','start_mismatch','end_mismatch','active_tail'})do
    local au=used;local bu=kind=='active_tail'and math.max(0,used-1)or used
    local a,b=make(au,bu,kind);local expected=cmp(a,b);local count=0
    for _=1,1000 do cmp(a,b)end
    local begin=vim.uv.hrtime();for _=1,loops do if cmp(a,b)then count=count+1 end end
    assert(count==(expected and loops or 0))
    rows[#rows+1]={multi=multi,backref=backref,used=used,case=kind,result=expected,ns=(vim.uv.hrtime()-begin)/loops}
   end
  end
  ffi.C.vim_regfree(m[0].prog)
 end
end
vim.fn.writefile({vim.json.encode({records=records,rows=rows})},vim.env.REOVIM_REPORT);vim.cmd('qa!')
