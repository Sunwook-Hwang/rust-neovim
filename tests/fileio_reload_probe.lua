local ffi=require('ffi')
ffi.cdef[[extern void *curbuf; void buf_reload(void *,int,bool);]]
local rows={}
local function bytes(path,text)
  local f=assert(io.open(path,'wb'));assert(f:write(text));f:close()
end
local function snapshot(label)
  rows[#rows+1]={label,vim.api.nvim_buf_get_lines(0,0,-1,false),vim.api.nvim_win_get_cursor(0),
                 vim.bo.modified,vim.bo.readonly,vim.bo.fileformat,vim.bo.fileencoding,
                 vim.fn.foldclosed(1),vim.fn.foldclosedend(1)}
end
for _,limit in ipairs({-1,0,2,100}) do
  for _,detect in ipairs({true,false}) do
    local name='reload-'..limit..'-'..tostring(detect)
    bytes(name,'first\nsecond\nthird\n')
    vim.cmd('silent edit! '..name)
    vim.bo.undofile=false
    vim.o.undoreload=limit
    vim.api.nvim_win_set_cursor(0,{3,2})
    vim.wo.foldmethod='manual'
    vim.cmd('1,2fold')
    bytes(name,'changed\r\n')
    local mode=vim.uv.fs_stat(name).mode
    vim.bo.readonly=true
    ffi.C.buf_reload(ffi.C.curbuf,mode,detect)
    snapshot('reload')
    pcall(vim.cmd,'silent undo');snapshot('undo')
    vim.bo.readonly=false
  end
end
for _,initial in ipairs({'','kept\nbytes\n','nul\0old\n','한글\n','long line '..string.rep('x',200)..'\n'}) do
  local path='lost'
  bytes(path,initial);vim.cmd('silent edit! lost')
  local mode=vim.uv.fs_stat(path).mode
  assert(os.remove(path))
  local ok,err=pcall(function()ffi.C.buf_reload(ffi.C.curbuf,mode,false)end)
  rows[#rows+1]={'missing',ok,tostring(err):match('E%d+') or '',vim.v.errmsg:match('E%d+') or ''}
  vim.v.errmsg=''
  snapshot('restore')
end
bytes('fold-reload','one\n  two\n  three\nfour\n')
vim.cmd('silent edit! fold-reload')
vim.wo.foldmethod='indent'
vim.cmd('split')
vim.wo.foldmethod='manual'
vim.cmd('2,3fold')
bytes('fold-reload','one\nnext\n')
ffi.C.buf_reload(ffi.C.curbuf,vim.uv.fs_stat('fold-reload').mode,false)
for _,win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
  vim.api.nvim_win_call(win,function() snapshot(vim.wo.foldmethod) end)
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
