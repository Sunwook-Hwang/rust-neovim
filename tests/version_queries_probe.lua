local ffi = require('ffi')
ffi.cdef[[
bool has_vim_patch(int n, int version);
int min_vim_version(void);
int highest_patch(void);
]]
local results = { ffi.C.min_vim_version(), ffi.C.highest_patch() }
assert(results[1] == 801 and results[2] == 2424)

for _, version in ipairs({ -1, 0, 704, 801, 802, 803, 900, 901, 902, 903 }) do
  local answers = {}
  for patch = -1, 5172 do
    answers[#answers + 1] = ffi.C.has_vim_patch(patch, version) and '1' or '0'
  end
  results[#results + 1] = vim.fn.sha256(table.concat(answers))
end

for _, version in ipairs({ '8.1', '8.2', '9.0', '9.1', '9.2' }) do
  local answers = {}
  for patch = 0, 5172 do
    answers[#answers + 1] = vim.fn.has('patch-' .. version .. '.' .. patch)
  end
  results[#results + 1] = vim.fn.sha256(table.concat(answers))
end

for _, version in ipairs({
  '', '0', '0.', '0.13', '0.13.', '0.13.0', '0.99', '1', '0.a.1',
  '00x.12.4tail', '0.0.0.extra', '0..0', '999999999999999999999999999999',
}) do
  results[#results + 1] = vim.fn.has('nvim-' .. version)
end
vim.fn.writefile({ vim.json.encode(results) }, assert(vim.env.REOVIM_REPORT))
