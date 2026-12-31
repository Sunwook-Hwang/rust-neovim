local ffi = require('ffi')
ffi.cdef[[char *arg_all(void); void xfree(void *);]]
local rows = {}
local function escaped()
  local p = ffi.C.arg_all()
  local text = ffi.string(p)
  ffi.C.xfree(p)
  return text
end
local function call(name, ...)
  local ok, result = pcall(vim.fn[name], ...)
  return ok and result or tostring(result):match('E%d+')
end
local function record(label)
  rows[#rows+1] = { label, 'current', vim.fn.argc(), vim.fn.argidx(), vim.fn.argv(), escaped() }
  for _, w in ipairs({ -1, 0, 1, 2, 99, vim.fn.win_getid(), '1', {42} }) do
    local ar = { label, w, call('argc',w), call('arglistid',w) }
    for _, i in ipairs({ -7,-1,0,1,8,'1',{42} }) do ar[#ar+1] = call('argv',i,w) end
    rows[#rows+1] = ar
  end
  for _, t in ipairs({0,1,2,99}) do
    for _, w in ipairs({0,1,2,99}) do rows[#rows+1] = {label, t, w, call('arglistid',w,t)} end
  end
end
vim.o.hidden=true
record('empty')
vim.cmd([[args arg1 arg\ two]])
vim.cmd('argadd ' .. vim.fn.fnameescape('back\\slash') .. ' ' .. vim.fn.fnameescape('tick`file'))
record('global')
vim.cmd('split')
vim.cmd('arglocal local1 local2 local3')
vim.cmd('next')
record('private')
vim.cmd('tab split')
record('shared')
vim.cmd('argglobal')
record('global from new tab')
vim.fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
