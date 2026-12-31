local text = 'a\0b'
local offsets = {}
for index = 0, 3 do
  offsets[#offsets + 1] = vim.str_byteindex(text, 'utf-32', index)
end
assert(vim.deep_equal(offsets, { 0, 1, 2, 3 }), vim.inspect(offsets))

local mixed = 'a' .. string.char(0) .. '😀'
assert(vim.str_byteindex(mixed, 'utf-32', 3) == #mixed)
assert(vim.str_byteindex(mixed, 'utf-16', 4) == #mixed)
