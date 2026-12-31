-- Exercise direct creation, merge, occupied temporary names and preservation after failure.
local dir = vim.fn.tempname()
vim.fn.mkdir(dir, 'p')
local path = dir .. '/nested/path/state'
local results = {}
local function save(label, bang)
  local ok, err = pcall(vim.cmd.wshada, { args = { path }, bang = bang })
  local rest = {}
  for _, p in ipairs(vim.fn.glob(path .. '.tmp.*', false, true)) do
    rest[#rest + 1] = p:sub(#path + 1)
  end
  results[#results + 1] = {
    label,
    ok,
    ok and '' or tostring(err):gsub(vim.pesc(dir), 'DIR'),
    vim.fn.filereadable(path),
    rest,
  }
end
vim.o.shada = "'10,!,<3,s10"
vim.g.SHADA_PROBE = 5
save('nested', true)
save('merge', false)
if vim.fn.has('unix') == 1 then
  assert(vim.uv.fs_chmod(path, 256))
  save('read-only owner', false)
  assert(vim.uv.fs_chmod(path, 384))
  vim.fn.delete(path .. '.tmp.a')
  assert(vim.uv.fs_symlink(path, path .. '.tmp.a'))
  save('temporary symlink', false)
  vim.fn.delete(path .. '.tmp.a')
end
vim.fn.writefile({ 'occupied' }, path .. '.tmp.a')
save('second name', false)
for i = 98, 122 do
  vim.fn.writefile({ 'occupied' }, path .. '.tmp.' .. string.char(i))
end
save('all occupied', false)
for i = 97, 122 do
  vim.fn.delete(path .. '.tmp.' .. string.char(i))
end
vim.fn.writefile({ 'bad shada file' }, path)
save('malformed input', false)
results[#results + 1] = { 'old file retained', vim.fn.readfile(path) }
save('forced replace', true)
vim.o.shadafile = 'NONE'
vim.fn.delete(dir, 'rf')
vim.fn.writefile({ vim.json.encode(results) }, assert(vim.env.REOVIM_REPORT))
