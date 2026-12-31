-- Function-level production-symbol checks; API calls only prepare/read fixtures.
local ffi=require('ffi')
ffi.cdef[[
extern void *curbuf;
char *ml_get(int);int ml_get_len(int);int ml_append(int,char*,int,bool);
int ml_delete(int);int ml_replace(int,char*,bool);
int ml_find_line_or_offset(void*,int,int*,bool);
typedef struct {int lnum,col,coladd;} storage_pos;
int inc(storage_pos*);int incl(storage_pos*);int dec(storage_pos*);int decl(storage_pos*);int gchar_pos(storage_pos*);
void ml_setmarked(int);int ml_firstmarked(void);void ml_clearmarked(void);
void ml_flush_line(void*,bool);
]]
local function same(expected)
 local got=vim.api.nvim_buf_get_lines(0,0,-1,true)
 assert(#got==#expected,'count '..#got..'/'..#expected)
 for i,s in ipairs(expected) do assert(got[i]==s,'line '..i);assert(ffi.C.ml_get_len(i)==#s);assert(ffi.string(ffi.C.ml_get(i))==s) end
end
local scenarios=0
for _,n in ipairs({1,2,31,257,2048}) do
 local expected={}
 for i=1,n do expected[i]=i%11==0 and ('한글🙂é'):rep(600) or ('line:'..i..':'):rep(i%29+1) end
 vim.api.nvim_buf_set_lines(0,0,-1,true,expected)
 same(expected)
 for _,where in ipairs({0,math.floor(n/2),n}) do
  local s=('insert:🙂:'..where):rep(80)
  assert(ffi.C.ml_append(where,ffi.cast('char*',s),0,false)==1)
  table.insert(expected,where+1,s);same(expected)
  assert(ffi.C.ml_delete(where+1)==1);table.remove(expected,where+1);same(expected)
 end
 for _,where in ipairs({1,math.max(1,math.floor(n/2)),n}) do
  for _,length in ipairs({0,1,4095,16384,17}) do
   local s=('r'):rep(length)
   assert(ffi.C.ml_replace(where,ffi.cast('char*',s),true)==1)
   expected[where]=s;same(expected)
  end
 end
 ffi.C.ml_clearmarked();ffi.C.ml_setmarked(n);ffi.C.ml_setmarked(1)
 assert(ffi.C.ml_firstmarked()==1)
 assert(ffi.C.ml_firstmarked()==(n==1 and 0 or n));assert(ffi.C.ml_firstmarked()==0)
 for ff=0,1 do
  vim.bo.fileformat=ff==0 and 'unix' or 'dos'
  local offset=0
  for i=1,#expected do assert(ffi.C.ml_find_line_or_offset(ffi.C.curbuf,i,nil,false)==offset,'offset '..i);offset=offset+#expected[i]+ff+1 end
 end
 scenarios=scenarios+1
end
vim.bo.fileformat='unix'
vim.api.nvim_buf_set_lines(0,0,-1,true,{'a한🙂é','', 'tail'})
local p=ffi.new('storage_pos[1]',{{1,0,7}})
for _,pair in ipairs({{1,0,97},{1,1,0xD55C},{1,4,0x1F642},{1,8,101}}) do
 p[0].lnum=pair[1];p[0].col=pair[2];assert(ffi.C.gchar_pos(p)==pair[3])
end
p[0].lnum=1;p[0].col=0;assert(ffi.C.inc(p)==0 and p[0].col==1)
assert(ffi.C.inc(p)==0 and p[0].col==4);assert(ffi.C.inc(p)==0 and p[0].col==8)
assert(ffi.C.inc(p)==2 and p[0].col==11);assert(ffi.C.incl(p)==1 and p[0].lnum==2 and p[0].col==0 and p[0].coladd==0)
assert(ffi.C.dec(p)==1 and p[0].lnum==1 and p[0].col==11)
assert(ffi.C.dec(p)==0 and p[0].col==8)
p[0].lnum=1;p[0].col=0;assert(ffi.C.dec(p)==-1)
p[0].lnum=3;p[0].col=4;assert(ffi.C.inc(p)==-1)
-- Inclusive controller timings: repeat append/delete on a prepared block tree.
local timings={}
for _,n in ipairs({8,64,256,2048}) do
 local lines={};for i=1,n do lines[i]='sample text' end
 vim.api.nvim_buf_set_lines(0,0,-1,true,lines)
 local text=ffi.new('char[13]','insert text')
 for _,fraction in ipairs({0,0.5,1}) do
  local pos=math.floor(n*fraction)
  local count=100000;local start=vim.uv.hrtime()
  for _=1,count do assert(ffi.C.ml_append(pos,text,0,false)==1);assert(ffi.C.ml_delete(pos+1)==1) end
  local elapsed=vim.uv.hrtime()-start;same(lines)
  timings[#timings+1]={n=n,fraction=fraction,ns=elapsed/count}
 end
end
ffi.cdef[[
typedef struct {void *buffer;int number,free_count;} storage_ref;
void set_bufref(storage_ref*,void*);void buf_inc_changedtick(void*);
bool bt_help(void*);bool bt_normal(void*);bool bt_quickfix(void*);bool bt_terminal(void*);bool bt_prompt(void*);bool bt_nofile(void*);bool buf_is_empty(void*);int get_highest_fnum(void);
]]
assert(not ffi.C.bt_normal(nil))
for _,kind in ipairs({'','acwrite','nofile','nowrite','prompt'}) do
 vim.bo.buftype=kind
 assert(ffi.C.bt_normal(ffi.C.curbuf)==(kind==''))
 assert(ffi.C.bt_nofile(ffi.C.curbuf)==(kind=='nofile'))
 assert(ffi.C.bt_prompt(ffi.C.curbuf)==(kind=='prompt'))
 assert(not ffi.C.bt_terminal(ffi.C.curbuf) and not ffi.C.bt_quickfix(ffi.C.curbuf) and not ffi.C.bt_help(ffi.C.curbuf))
end
vim.bo.buftype=''
local ref=ffi.new('storage_ref[1]');ffi.C.set_bufref(ref,ffi.C.curbuf)
assert(ref[0].buffer==ffi.C.curbuf and ref[0].number==vim.api.nvim_get_current_buf())
ffi.C.set_bufref(ref,nil);assert(ref[0].buffer==nil and ref[0].number==0)
local tick=vim.api.nvim_buf_get_changedtick(0);ffi.C.buf_inc_changedtick(ffi.C.curbuf);assert(vim.api.nvim_buf_get_changedtick(0)==tick+1)
assert(ffi.C.get_highest_fnum()>=vim.api.nvim_get_current_buf())
vim.api.nvim_buf_set_lines(0,0,-1,true,{''});assert(ffi.C.buf_is_empty(ffi.C.curbuf))
vim.api.nvim_buf_set_lines(0,0,-1,true,{'x'});assert(not ffi.C.buf_is_empty(ffi.C.curbuf))
io.stdout:write(vim.json.encode({buffer=true,scenarios=scenarios,positions=true,timings=timings})..'\n')
