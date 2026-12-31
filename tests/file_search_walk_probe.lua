local ffi = require('ffi')
ffi.cdef[[
typedef struct {char *data; size_t size;} WalkString;
typedef struct WalkStack WalkStack;
struct WalkStack {WalkStack *prev; WalkString fixed, wild; char **names; int n, i, stage, level, empty;};
typedef struct { WalkStack *stack; void *files, *dirs, *file_lists, *dir_lists;
 WalkString file, start, fixed, wild; int level; WalkString *stops; int what, tag; } Walk;
Walk *vim_findfile_init(char *,char *,size_t,char *,int,int,int,Walk *,int,char *);
char *vim_findfile(Walk *);
void vim_findfile_cleanup(Walk *);
void xfree(void *);
char *reovim_file_search_next(void *, unsigned, const void *);
extern bool got_int;
extern int emsg_silent;
]]
local C,rows=ffi.C,{}
local tmp,old=vim.fn.tempname(),vim.uv.cwd()
for _,d in ipairs({'a/b/c','a/alt','x/b','x/c','semi;dir/q','sp ace/é'}) do vim.fn.mkdir(tmp..'/'..d,'p') end
assert(vim.uv.chdir(tmp))
local root=vim.uv.cwd()
for _,f in ipairs({'target','a/target','a/b/target','a/b/c/target.h','a/alt/target','x/b/target.h',
                    'x/c/target','semi;dir/q/target','sp ace/é/target','a/b/ref','x/b/ref'}) do vim.fn.writefile({},f) end
assert(vim.uv.fs_link('a/target','x/target'))
assert(vim.uv.fs_symlink('a/b','linked',{dir=true}))
vim.bo.suffixesadd='.h'
local function buf(s) if s~=nil then return ffi.new('char[?]',#s+1,s) end return nil end
local function txt(p,len)
  if p==nil then return false end
  return (ffi.string(p,len):gsub(vim.pesc(root),'<root>'):gsub('[^ -~]',function(c)return ('%%%02x'):format(c:byte())end))
end
local function snapshot(p)
  local stops,stack={},{}
  if p.stops~=nil then
    local i=0
    while p.stops[i].data~=nil do stops[#stops+1]=txt(p.stops[i].data,p.stops[i].size);i=i+1 end
  end
  local s=p.stack
  while s~=nil do
    local names={}
    for i=0,s.n-1 do names[#names+1]=txt(s.names[i])end
    stack[#stack+1]={txt(s.fixed.data,s.fixed.size),txt(s.wild.data,s.wild.size),names,s.i,s.stage,s.level,s.empty}
    s=s.prev
  end
  return {txt(p.file.data,p.file.size),txt(p.start.data,p.start.size),txt(p.fixed.data,p.fixed.size),txt(p.wild.data,p.wild.size),
          p.level,p.what,p.tag,stops,stack}
end
C.emsg_silent=C.emsg_silent+1
assert(C.vim_findfile(nil)==nil)
local cases={
 {'**',nil,nil}, {'**0',nil,nil}, {'**01',nil,nil}, {'**+2',nil,nil}, {'**127',nil,nil},
 {'**128',nil,nil}, {'**254',nil,nil}, {'**255',nil,nil}, {'**-3',nil,nil}, {'**not-valid',nil,nil},
 {'a/**1x',nil,nil}, {'a/b/*',nil,nil}, {'a/**2/**1',nil,nil}, {'sp ace/*',nil,nil},
 {'semi;dir/*',nil,nil},{'./**2',nil,'a/b/ref'},{'./**2',nil,root..'/x/b/ref'},
 {root..'/a/**1',nil,nil},{'missing/child/*',nil,nil},{'../missing/*',nil,nil},
 {'http://example.invalid',nil,nil},{'',root,nil},{'',root..'/a;'..root,nil},
 {'',';;;',nil},{'', 'a;x',nil},{string.rep('q',8192),nil,nil},{'a/'..string.rep('*a',5000),nil,nil},
}
for _,level in ipairs({0,1,4}) do
  for _,tag in ipairs({0,1}) do
    for i,case in ipairs(cases) do
      local path,stop,related=unpack(case,1,3)
      if stop~=nil then assert(vim.uv.chdir(root..'/a/b/c')) else assert(vim.uv.chdir(root)) end
      vim.v.errmsg=''
      local ctx=C.vim_findfile_init(buf(path),buf('target'),6,buf(stop),level,0,0,nil,tag,buf(related))
      rows[#rows+1]={'init',level,tag,i,ctx~=nil,ctx~=nil and snapshot(ctx) or false,vim.v.errmsg}
      if ctx~=nil and i<#cases then
        for step=1,30 do
          -- Constrain the unlimited-parent input to one result before cleanup.
          if stop==';;;' and step>1 then break end
          local hit=C.vim_findfile(ctx)
          rows[#rows+1]={'next',i,step,txt(hit),snapshot(ctx)}
          if hit==nil then break end
          C.xfree(hit)
        end
      end
      C.vim_findfile_cleanup(ctx)
    end
  end
end
assert(vim.uv.chdir(root))
local long_name=string.rep('f',8192)
local too_long=C.vim_findfile_init(buf('a'),buf(long_name),#long_name,nil,5,0,0,nil,0,nil)
assert(too_long~=nil)
assert(C.vim_findfile(too_long)==nil)
C.vim_findfile_cleanup(too_long)
local ctx=C.vim_findfile_init(buf('**2'),buf('target'),6,nil,5,0,0,nil,0,nil)
C.got_int=true
local hit=C.vim_findfile(ctx)
C.got_int=false
assert(hit==nil)
rows[#rows+1]={'interrupted',snapshot(ctx)}
hit=C.vim_findfile(ctx)
rows[#rows+1]={'resumed',txt(hit),snapshot(ctx)}
C.xfree(hit)
-- The Rust iterator re-establishes active visited headers after a full reset.
if pcall(function()return C.reovim_file_search_next end) then
  ctx=C.vim_findfile_init(buf('a'),buf('target'),6,nil,4,1,0,ctx,0,nil)
  assert(ctx~=nil)
  hit=C.vim_findfile(ctx)
  assert(hit~=nil and ffi.string(hit)=='a/target')
  C.xfree(hit)
end
C.vim_findfile_cleanup(ctx)
C.emsg_silent=C.emsg_silent-1
assert(vim.uv.chdir(old))
vim.fn.delete(tmp,'rf')
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
