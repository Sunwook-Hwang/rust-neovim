local ffi, uv = require('ffi'), vim.uv
ffi.cdef[[
int os_expand_wildcards(int, char **, int *, char ***, int);
void xfree(void *);
extern int secure, sandbox;
]]
local C, rows = ffi.C, {}
local function expand(label, patterns, flags)
  local list=ffi.new('char *[?]',math.max(1,#patterns))
  local keep={}
  for i,s in ipairs(patterns) do
    local p=ffi.new('char[?]',#s+1)
    ffi.copy(p,s); keep[i]=p; list[i-1]=p
  end
  local count,files=ffi.new('int[1]',-1),ffi.new('char **[1]')
  local ok=C.os_expand_wildcards(#patterns,list,count,files,flags)
  local names={}
  for i=0,count[0]-1 do
    names[#names+1]=ffi.string(files[0][i]); C.xfree(files[0][i])
  end
  rows[#rows+1]={label,ok,count[0],files[0]~=nil,names}
  C.xfree(files[0])
end
local start=assert(uv.cwd())
local root=vim.fn.tempname()
assert(uv.fs_mkdir(root,448))
assert(uv.chdir(root))
local function write(path,data)
  local f=assert(io.open(path,'wb'));assert(f:write(data));f:close()
end
for _,name in ipairs({'one.txt','two words.txt','α.txt','dollar$.txt','a run','plain','aλ'}) do
  write(name,'')
end
assert(uv.fs_chmod('a run',493))
assert(uv.fs_mkdir('folder',448))
write('folder/nested.txt','')
for i,pats in ipairs({{},{'missing'},{'a\\ b','foo\\\\bar','two words'},{'aλ'}}) do
  for _,f in ipairs({0,1,2,3,7,67}) do expand('literal '..i..' '..f,pats,f) end
end
if ffi.os ~= 'Windows' then
  vim.o.shell='/bin/sh'
  for _,k in ipairs({'sandbox','secure'}) do
    local old=C[k]; C[k]=1
    expand(k..' literal',{'plain'},3)
    expand(k..' command',{'\x60printf one.txt\x60'},3+32)
    rows[#rows+1]={'guard',k,C[k]}
    C[k]=old
  end
  local fixture=[=[#!/bin/sh
printf '%s\n' "$@" > "$NVIM_GLOB_ARGV"
for last do :; done
temp=${last#*>}
temp=${temp%% *}
temp=${temp%&}
cat "$NVIM_GLOB_PAYLOAD" >"$temp"
]=]
  vim.env.NVIM_GLOB_PAYLOAD=root..'/payload'
  vim.env.NVIM_GLOB_ARGV=root..'/args'
  -- Simulate zsh before it learned NUL separators, then its permanent switch to NULs.
  for _,target in ipairs({'oldzsh','oldcsh','generic','testsh'}) do
    local shell=root..'/'..target
    write(shell,fixture); assert(uv.fs_chmod(shell,493)); vim.o.shell=shell
    for i,s in ipairs({'one.txt two words.txt','one.txt\0two words.txt\0','one.txt two words.txt',
                        'one.txt\n  two words.txt\n','\none.txt\n','one.txt  plain\nrest',
                        'plain\0\0aλ\0','\0',''}) do
      write(vim.env.NVIM_GLOB_PAYLOAD,s)
      expand(target..' payload '..i,{'unused*'},2+4+32)
    end
  end
  for _,target in ipairs({'fakecsh','fakezsh','fakebash','fake-sh','fishmock','generic'}) do
    write(root..'/'..target,fixture)
    assert(uv.fs_chmod(root..'/'..target,493))
    vim.o.shell=root..'/'..target
    for i,case in ipairs({
      {{'*','dollar$','a\\ b','é','a;*'},2+32},
      {{'$variable','*',[[a\z*]],[[a\\b*]],'q"*.txt',"a'*"},2+32+2048},
      {{'`printf hi &  `'},3+32},
      {{'*','`printf hi`','*\\'},3+32+4},
    }) do
      write(vim.env.NVIM_GLOB_PAYLOAD,'one.txt')
      expand(target..' command '..i,case[1],case[2])
      local args=table.concat(vim.fn.readfile(vim.env.NVIM_GLOB_ARGV,'b'),'\n')
      args=args:gsub('>[^ &\n]+','><temp>')
      rows[#rows+1]={target..' argv '..i,args}
    end
  end
  for _,shell in ipairs({'/bin/sh','/bin/bash','/bin/zsh','/bin/csh'}) do
    if vim.fn.executable(shell)==1 then
      vim.o.shell=shell; vim.env.NVIM_GLOB_NAME='one.txt'
      local opts={3+32,1+32,2+32,3+4+32,2+64+32,2+64+8192+32}
      for i,pats in ipairs({{'*'},{'*.txt'},{'folder','*.txt'},{'./a*'},
                   {'missing*'},{'**/*.txt'},{'a\\ run','two words*'},
                   {'dollar\\$*'},{'\x60printf one.txt\x60','*.txt'},
                   {'\x60printf "one.txt\\n  two words.txt\\n"\x60'},
                   {'\x60exit 7\x60'},{'\x60printf one.txt & \x60'}}) do
        for _,f in ipairs(opts) do expand(shell..' '..i..' '..f,pats,f) end
      end
      for _,f in ipairs({3+32,3+32+2048,3+4+32+2048}) do
        expand(shell..' dollars '..f,{'$NVIM_GLOB_NAME'},f)
      end
    end
  end
  vim.o.shell=root..'/missing-shell'
  expand('missing shell',{'*'},3+32)
  expand('missing shell fallback',{'nothing*','missing?'},3+32+4)
  expand('missing shell backtick',{'\x60printf x\x60'},3+32+4)
end
assert(uv.chdir(start))
assert(vim.fn.delete(root,'rf')==0)
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
