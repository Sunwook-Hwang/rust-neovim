local uv, rows = vim.uv, {}
local function hex(s)
  return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end))
end
local function row(...) rows[#rows + 1] = { ... } end
local function contents()
  return vim.tbl_map(hex, vim.api.nvim_buf_get_lines(0, 0, -1, false))
end
local root = vim.fn.tempname()
assert(uv.fs_mkdir(root, 448))
local script, input, output = root..'/fixture.lua', root..'/bytes.bin', root..'/stdin.bin'
local function bytes(path,data)
  local f=assert(io.open(path,'wb')); assert(f:write(data)); f:close()
end
bytes(script, [[
local mode, path = arg[1], arg[2]
if mode == 'read' then
  local f=assert(io.open(path,'rb')); io.stdout:write(f:read('*a')); f:close()
elseif mode == 'write' then
  local f=assert(io.open(path,'wb')); assert(f:write(io.stdin:read('*a'))); f:close()
end
]])
local function cmd(mode,path)
  return vim.fn.shellescape(vim.v.progpath)..' -l '..vim.fn.shellescape(script)
    ..' '..mode..' '..vim.fn.shellescape(path)
end
for _, bin in ipairs({ false,true }) do
  for _, data in ipairs({ '', '\r', '\n', '\r\n', 'a\rb', 'a\nb', 'a\r\nb',
    'a\0b\0', '\0\n\r\0\r\n', 'α\nλ\n', 'tail' }) do
    vim.cmd('enew!')
    vim.bo.binary = bin
    vim.api.nvim_buf_set_lines(0,0,-1,true,{ 'existing' })
    bytes(input,data)
    vim.cmd('silent 1read !'..cmd('read',input))
    assert(vim.v.shell_error==0)
    row('read',bin,hex(data),contents(),vim.api.nvim_win_get_cursor(0))
  end
end
for _, eol in ipairs({false,true}) do
  for _, bin in ipairs({false,true}) do
    for _, ff in ipairs({'unix','dos','mac'}) do
      vim.cmd('enew!')
      vim.bo.binary=bin
      vim.bo.fileformat=ff
      vim.bo.endofline=eol
      vim.api.nvim_buf_set_lines(0,0,-1,true,{'α','a\0b','tail'})
      vim.cmd('silent 1,3write !'..cmd('write',output))
      assert(vim.v.shell_error==0)
      local f=assert(io.open(output,'rb'))
      row('input',bin,eol,ff,hex(f:read('*a')))
      f:close()
    end
  end
end
for _, size in ipairs({0, 7, 8, 9, 4095, 4096, 4097, 32769, 100000}) do
  local data=('A\0π\r\n'):rep(math.floor(size/6)+1):sub(1,size)
  bytes(input,data)
  local captured=vim.fn.system(cmd('read',input))
  row('capture',size,#captured,vim.fn.sha256(captured))
end
assert(vim.fn.delete(root,'rf')==0)
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
