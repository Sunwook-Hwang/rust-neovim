local ffi=require('ffi')
ffi.cdef[[int vim_rename(const char *,const char *); int vim_copyfile(const char *,const char *);]]
local C,uv,rows=ffi.C,vim.uv,{}
local function setup(dir,kind)
 vim.fn.mkdir(dir)
 local function put(file,s) vim.fn.writefile({s},dir..'/'..file,'b') end
 if kind=='missing' then put('dst','keep')
 elseif kind=='collision' then put('src','source');put('dst','target')
 elseif kind=='hard' then put('src','hard');assert(uv.fs_link(dir..'/src',dir..'/dst'))
 elseif kind=='link' or kind=='dangling' then
   if kind=='link' then put('target','target') end
   assert(uv.fs_symlink('target',dir..'/src'))
 elseif kind=='directory' then vim.fn.mkdir(dir..'/src');put('src/data','entry')
 elseif kind=='temp-collision' then put('src','hard');assert(uv.fs_link(dir..'/src',dir..'/dst'));put('123','collision')
 else put('src','source') end
end
local function state(name)
 local st=uv.fs_lstat(name)
 if not st then return 'absent' end
 if st.type=='link' then return 'link:'..uv.fs_readlink(name) end
 if st.type=='directory' then return 'dir:'..table.concat(vim.fn.readdir(name),',') end
 return 'file:'..table.concat(vim.fn.readfile(name,'b'),'|')
end
for _,op in ipairs({'copy','rename'}) do
 for _,ic in ipairs({false,true}) do
  vim.o.fileignorecase=ic
  for _,kind in ipairs({'plain','missing','collision','hard','link','dangling','directory','temp-collision'}) do
   for index,to in ipairs({'dst','src','SRC','missing/sub'}) do
    local dir=op..tostring(ic)..kind..index
    setup(dir,kind)
    local from,dest=dir..'/src',dir..'/'..to
    local code=op=='copy' and C.vim_copyfile(from,dest) or C.vim_rename(from,dest)
    local files={}
    for _,name in ipairs(vim.fn.readdir(dir)) do files[#files+1]={name,state(dir..'/'..name)} end
    rows[#rows+1]={op,ic,kind,to,code,files}
   end
  end
 end
end
local shm=uv.fs_stat('/dev/shm')
if shm and shm.dev~=uv.fs_stat('.').dev then
  local remote=assert(uv.fs_mkdtemp('/dev/shm/reovim-fileio-XXXXXX'))
  vim.fn.writefile({'across devices'},'cross-source')
  local to=remote..'/copy'
  rows[#rows+1]={'cross-device',C.vim_rename('cross-source',to),state('cross-source'),state(to)}
  assert(uv.fs_unlink(to));assert(uv.fs_rmdir(remote))
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
