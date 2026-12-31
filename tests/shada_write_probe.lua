-- Exercise write options and record order with two tabs, multiple windows and marks.
local out, root = {}, vim.fn.tempname()
vim.fn.mkdir(root, 'p')
local state = root .. '/state'
for _, name in ipairs({ 'first', 'second' }) do
  vim.fn.writefile({ 'zero', 'one', 'two' }, root .. '/' .. name)
end
vim.cmd.edit(vim.fn.fnameescape(root .. '/first'))
vim.cmd.normal({ '2GmAmagg', bang = true })
vim.cmd.tabedit(vim.fn.fnameescape(root .. '/second'))
vim.cmd.normal({ '3GmBmbgg', bang = true })
vim.cmd.split()
vim.fn.histadd(':', 'stateone')
vim.fn.histadd(':', 'statetwo')
vim.fn.setreg('z', { 'a', 'b' }, 'V')
vim.g.SHADA_WRITE = 123
local function snap(option)
  vim.o.shada = option
  vim.cmd.wshada({ args = { state }, bang = true })
  local f = assert(io.open(state, 'rb'))
  local data = f:read('*a')
  f:close()
  local i = 1
  local unpack = vim.mpack.Unpacker()
  local kinds = {}
  while i <= #data do
    local k, n, stamp
    k, i = unpack(data, i)
    stamp, i = unpack(data, i)
    n, i = unpack(data, i)
    local v = vim.mpack.decode(data:sub(i, i + n - 1))
    i = i + n
    if k == 1 then
      kinds[#kinds + 1] = { k, v.generator, v.max_kbyte, v.encoding }
    elseif k == 5 then
      kinds[#kinds + 1] = { k, v.n, #v.rc }
    elseif k == 6 then
      kinds[#kinds + 1] = { k, v[1], v[2] }
    elseif k == 7 or k == 8 or k == 10 or k == 11 then
      kinds[#kinds + 1] = { k, v.n or 0, v.f:match('[^/\\]+$'), v.l or 1, v.c or 0 }
    elseif k == 9 then
      local paths = {}
      for _, b in ipairs(v) do
        paths[#paths + 1] = { b.f:match('[^/\\]+$'), b.l or 1 }
      end
      kinds[#kinds + 1] = { k, paths }
    else
      kinds[#kinds + 1] = { k, v }
    end
  end
  out[#out + 1] = { option, kinds }
end
for _, option in ipairs({
  "'20,!,%,<4,s10,:10",
  "'0,<0,s10,:0,/0,f0",
  "'1,<1,s1,:1,%1",
  "'20,s0",
  "'2,!,%,<4,s10,:10",
}) do
  snap(option)
end
vim.o.shadafile = 'NONE'
vim.fn.delete(root, 'rf')
vim.fn.writefile({ vim.json.encode(out) }, assert(vim.env.REOVIM_REPORT))
