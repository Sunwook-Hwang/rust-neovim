local cases = {
  ascii_width = ('abcdefgh'):rep(64),
  cjk_width = ('한글日本語'):rep(32),
  greek_width = ('αβγδεζηθ'):rep(32),
  mixed_width = ('한글🙂é ©️ αβ '):rep(24),
}
local result, checksum = {}, 0
for _, name in ipairs({"ascii_width", "cjk_width", "greek_width", "mixed_width"}) do
  local text = cases[name]
  local start = vim.uv.hrtime()
  for _ = 1, 20000 do checksum = checksum + vim.fn.strdisplaywidth(text) end
  result[name] = (vim.uv.hrtime() - start) / 1e6
end
for _, name in ipairs({"ascii_width", "cjk_width", "greek_width", "mixed_width"}) do
  local start = vim.uv.hrtime()
  for _ = 1, 20000 do checksum = checksum + vim.fn.strwidth(cases[name]) end
  result['string_' .. name] = (vim.uv.hrtime() - start) / 1e6
end
vim.fn.setcellwidths({{0x1f300, 0x1faff, 1}})
local start = vim.uv.hrtime()
for _ = 1, 20000 do checksum = checksum + vim.fn.strdisplaywidth(cases.mixed_width) end
result.custom_width = (vim.uv.hrtime() - start) / 1e6
assert(checksum > 0)
io.write(vim.json.encode(result))
vim.cmd('qa!')
