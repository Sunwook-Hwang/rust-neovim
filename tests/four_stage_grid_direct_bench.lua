local ffi=require('ffi')
ffi.cdef[[typedef struct {int start,end;bool clear_next;} GridDelta;GridDelta reovim_grid_update(uint32_t*,int32_t*,int32_t*,size_t,const uint32_t*,const int32_t*,const int32_t*,size_t,size_t,bool);]]
local rows={}
for _,width in ipairs({0,1,2,8,80,160,1000,4096})do
 for _,kind in ipairs({'unchanged','changed','wide','force'})do
  local c,a,v,nc,na,nv=ffi.new('uint32_t[?]',width+1),ffi.new('int32_t[?]',width+1),ffi.new('int32_t[?]',width+1),ffi.new('uint32_t[?]',width+1),ffi.new('int32_t[?]',width+1),ffi.new('int32_t[?]',width+1)
  for i=0,width do c[i]=65;nc[i]=(kind=='changed' or kind=='wide')and 66 or 65;a[i]=1;na[i]=2;nv[i]=i end
  if kind=='unchanged'then for i=0,width do na[i]=1 end end
  if kind=='wide'then for i=1,width-1,2 do nc[i]=0 end end
  local force=kind~='unchanged' -- keep the changed kernel active without timed reset/copy work
  local function run()return ffi.C.reovim_grid_update(c,a,v,width+1,nc,na,nv,0,width,force)end
  for _=1,100 do run()end
  local loops=10000;local sum=0;local t=vim.uv.hrtime()
  for _=1,loops do local d=run();sum=sum+d.start+d['end'] end
  local ns=(vim.uv.hrtime()-t)/loops
  local d=run();for i=0,width-1 do assert(v[i]==nv[i]);assert(c[i]==nc[i]);assert(a[i]==(kind=='unchanged'and 1 or 2))end
  rows[#rows+1]={function_name='reovim_grid_update',width=width,kind=kind,force=force,checksum=sum,start=d.start,ending=d['end'],clear_next=d.clear_next,ns=ns}
 end
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT)
