local ffi=require('ffi')
ffi.cdef[[
extern void *curbuf;
extern bool did_check_timestamps,need_check_timestamps;
extern int no_check_timestamps,allbuf_lock;
int check_timestamps(int);
int buf_check_timestamp(void *);
]]
local C,uv,rows=ffi.C,vim.uv,{}
vim.o.hidden=true
vim.o.autoread=false
local clock=1700000000
local function touch(path)
  clock=clock+3
  assert(uv.fs_utime(path,clock,clock))
end
local function put(path,content)
  local f=assert(io.open(path,'wb'));assert(f:write(content));f:close();touch(path)
end
for _,focus in ipairs({0,1}) do
 for _,disabled in ipairs({0,1}) do
  for _,already in ipairs({false,true}) do
   for _,lock in ipairs({0,1}) do
    C.did_check_timestamps=already;C.need_check_timestamps=false
    C.no_check_timestamps=disabled;C.allbuf_lock=lock
    local r=C.check_timestamps(focus)
    rows[#rows+1]={'global',focus,disabled,already,lock,r,C.did_check_timestamps,C.need_check_timestamps}
   end
  end
 end
end
C.no_check_timestamps=0;C.allbuf_lock=0
local group=vim.api.nvim_create_augroup('TimestampProbe',{clear=true})
for _,reason in ipairs({'changed','conflict','mode','time','deleted','new'}) do
 for _,choice in ipairs({'reload','edit','ignore'}) do
  local path='file-'..reason..choice
  if reason~='new' then put(path,'old\n') end
  vim.cmd('silent edit! '..path)
  vim.bo.undofile=false
  vim.bo.autoread=false
  local events={}
  vim.api.nvim_clear_autocmds({group=group})
  vim.api.nvim_create_autocmd('FileChangedShell',{group=group,callback=function()
    events[#events+1]=vim.v.fcs_reason
    events[#events+1]=C.buf_check_timestamp(C.curbuf)
    vim.v.fcs_choice=choice
  end})
  vim.api.nvim_create_autocmd('FileChangedShellPost',{group=group,callback=function()
    events[#events+1]='post'
  end})
  if reason=='changed' or reason=='new' then put(path,'first\r\nother\r\n')
  elseif reason=='conflict' then
    vim.api.nvim_set_current_line('in editor');put(path,'different\n')
  elseif reason=='mode' then
    assert(uv.fs_chmod(path,256));touch(path)
  elseif reason=='time' then touch(path)
  else assert(os.remove(path)) end
  local r=C.buf_check_timestamp(C.curbuf)
  local r2=C.buf_check_timestamp(C.curbuf)
  rows[#rows+1]={reason,choice,r,r2,events,vim.api.nvim_buf_get_lines(0,0,-1,false),vim.bo.modified,vim.bo.fileformat}
 end
end
vim.api.nvim_del_augroup_by_id(group)
vim.cmd('silent enew!')
C.need_check_timestamps=true
rows[#rows+1]={'unnamed',C.buf_check_timestamp(C.curbuf),C.need_check_timestamps}
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
