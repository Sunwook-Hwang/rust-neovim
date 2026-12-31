local ffi, uv, rows = require('ffi'), vim.uv, {}
ffi.cdef[[
char *get_cmd_output(char *, char *, int, size_t *);
int call_shell(char *, int, char *);
int os_call_shell(char *, int, char *);
char **shell_build_argv(const char *, const char *);
int os_system(char **, const char *, size_t, char **, size_t *);
void xfree(void *);
extern int secure, sandbox;
]]
local C=ffi.C
local function row(...) rows[#rows+1]={...} end
local function hex(s)return(s:gsub('.',function(c)return('%02x'):format(c:byte())end))end
local function cbuf(s)local data=ffi.new('char[?]',#s+1);ffi.copy(data,s);return data end
local root=vim.fn.tempname()
assert(uv.fs_mkdir(root,448))
local script=root..'/fixture.lua'
assert(vim.fn.writefile({
  'local m=arg[1]',
  'if m=="binary" then io.stdout:write("A"..string.char(0).."B\\r\\nλ")',
  'elseif m=="stdin" then io.stdout:write(io.stdin:read("*a"))',
  'elseif m=="stderr" then io.stderr:write("stderr!")',
  'elseif m=="status" then os.exit(7) end',
},script)==0)
local function command(mode)
  return vim.fn.shellescape(vim.v.progpath)..' -l '..vim.fn.shellescape(script)..' '..mode
end
local input=root..'/input'
local f=assert(io.open(input,'wb'));f:write('private\0bytes\n');f:close()
for _,mode in ipairs({'empty','stdin','binary','stderr','status'}) do
  for _,want_len in ipairs({false,true}) do
    local n=ffi.new('size_t[1]',12345)
    local p=C.get_cmd_output(cbuf(command(mode)),mode=='stdin' and cbuf(input) or nil,8,want_len and n or nil)
    if p==nil then row('redirected',mode,want_len,false)
    else
      row('redirected',mode,want_len,want_len and tonumber(n[0]) or false,hex(want_len and ffi.string(p,n[0]) or ffi.string(p)))
      C.xfree(p)
    end
  end
  for _,want_output in ipairs({false,true}) do
    local n=ffi.new('size_t[1]',12345);local out=ffi.new('char *[1]')
    local data='private\0input\r\n'
    local status=C.os_system(C.shell_build_argv(command(mode),nil),data,#data,want_output and out or nil,n)
    row('collected',mode,want_output,status,tonumber(n[0]),out[0]~=nil and hex(ffi.string(out[0],n[0])) or false)
    C.xfree(out[0])
  end
  for _,flags in ipairs({2,2+8,64}) do
    local code=C.call_shell(cbuf(command(mode)),flags,nil)
    row('call_shell',mode,flags,code,vim.v.shell_error)
  end
end
for _,field in ipairs({'secure','sandbox'}) do
  local prior=C[field]
  C[field]=1
  local result=C.get_cmd_output(cbuf(command('binary')),nil,8,nil)
  local after=C[field]
  C[field]=prior
  row('restricted',field,result==nil,after)
  C.xfree(result)
end
local profile=root..'/profile'
vim.cmd('profile start '..vim.fn.fnameescape(profile))
row('profiled shell',C.call_shell(cbuf(command('status')),2+8,nil),vim.v.shell_error)
vim.cmd('profile stop')
row('profile saved',uv.fs_stat(profile)~=nil)
local old=vim.o.shell
vim.o.shell=root..'/missing-shell'
local out,n=ffi.new('char *[1]'),ffi.new('size_t[1]',123)
local code=C.os_system(C.shell_build_argv('never-run',nil),nil,0,out,n)
row('missing shell',code,tonumber(n[0]),out[0]==nil)
vim.o.shell=old
assert(vim.fn.delete(root,'rf')==0)
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
