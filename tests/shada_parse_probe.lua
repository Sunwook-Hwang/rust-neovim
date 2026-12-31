-- Frame individual MessagePack objects and observe :rshada diagnostics and recovery.
local path, out = vim.fn.tempname(), {}
local function frame(kind, body)
  return vim.mpack.encode(kind) .. vim.mpack.encode(27) .. vim.mpack.encode(#body) .. body
end
local function try(name, records)
  local f = assert(io.open(path, 'wb'))
  f:write(records)
  f:close()
  local ok, err = pcall(vim.cmd.rshada, { args = { path }, bang = true })
  out[#out + 1] =
    { name, ok, ok and '' or tostring(err):gsub(vim.pesc(path), 'FILE'), vim.fn.histget(':', -1) }
end
local scenarios = {
  { 'search missing', 2, { sm = true } },
  { 'search wrong', 2, { sp = 23 } },
  { 'search valid', 2, { sp = 'pattern', future = { 2, 3 } } },
  { 'mark inconsistent', 8, { f = 'test', n = 65 } },
  { 'mark missing', 7, { l = 2 } },
  { 'mark line', 10, { f = 'test', l = 0 } },
  { 'mark column', 7, { f = 'test', c = -2 } },
  { 'register empty', 5, { n = 97, rc = {} } },
  { 'register invalid', 5, { n = 97, rc = { 1 } } },
  { 'register valid', 5, { n = 97, rc = { 's' }, extra = 42 } },
  { 'history too short', 4, { 1 } },
  { 'history type', 4, { 'type', 'value' } },
  { 'history text', 4, { 0, 36 } },
  { 'history zero', 4, { 0, 's\0x' } },
  { 'separator absent', 4, { 1, 'a' } },
  { 'separator type', 4, { 1, 'b', false } },
  { 'extra elements', 4, { 0, 'entry', { extra = 1 } } },
  { 'variable type', 6, { 'ShaDa', 's', 7 } },
  { 'variable name', 6, { 8, 42 } },
  { 'sub type', 3, { 3 } },
  { 'buflist line', 9, { { f = 'test', l = -2 } } },
  { 'buflist missing', 9, { { c = 3 } } },
  { 'buflist wrong', 9, { false } },
}
vim.o.shada = "'20,!,%,:20"
for _, v in ipairs(scenarios) do
  try(v[1], frame(v[2], vim.mpack.encode(v[3])) .. frame(4, vim.mpack.encode({ 0, 'after' })))
end
try('first unknown malformed', frame(66, string.char(0x91)))
try('first unknown extra', frame(66, string.char(0x91, 1, 2)))
try('first unknown valid', frame(66, vim.mpack.encode({ 'future' })))
try('item zero', frame(0, string.char(1)))
vim.o.shadafile = 'NONE'
vim.fn.delete(path)
vim.fn.writefile({ vim.json.encode(out) }, assert(vim.env.REOVIM_REPORT))
