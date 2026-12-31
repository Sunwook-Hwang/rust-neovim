local ffi=require('ffi')
ffi.cdef[[
extern void *curwin;
extern bool arg_had_last;
bool editing_arg_idx(void *);
void check_arg_idx(void *);
]]
local rows={}
vim.o.hidden=true
for _,file in ipairs({'a','b','c','outside'}) do vim.fn.writefile({},file) end
local alias=vim.uv.fs_link('a','alias')
local function run(cmd)
  vim.cmd(cmd)
  local C=ffi.C
  local before=C.arg_had_last
  local editing=C.editing_arg_idx(C.curwin)
  C.check_arg_idx(C.curwin)
  rows[#rows+1]={cmd,vim.fn.argv(),vim.fn.argidx(),editing,before,C.arg_had_last,vim.fn.arglistid()}
end
for _,cmd in ipairs({'args a b c','edit c','edit outside','argument 2','argadd a ./a b c','argdedupe',
                     'arglocal','split','edit outside','argument 3','tab split','argadd x y',
                     'tabprevious','argglobal','last','%argdelete','argadd missing ./missing',
                     'argdedupe','argument 1','file renamed','args a b c','edit outside'}) do run(cmd) end
if alias then run('edit alias') end
vim.fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
