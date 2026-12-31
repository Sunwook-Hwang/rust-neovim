local ffi = require('ffi')
ffi.cdef'int tabstop_padding(int, int64_t, const int32_t *);'
local rows = {}
for _, widths in ipairs({ false, {}, { 1 }, { 4 }, { 2, 4, 3 }, { 8, 1, 16, 2 } }) do
  local vts
  if widths then
    vts = ffi.new('int32_t[?]', #widths + 1)
    vts[0] = #widths
    for i, w in ipairs(widths) do vts[i] = w end
  end
  for _, fixed in ipairs({ 0, 1, 3, 8, 16, 127 }) do
    for col = 0, 256 do
      local padding = ffi.C.tabstop_padding(col, fixed, vts)
      assert(padding >= 1)
      rows[#rows + 1] = padding
    end
  end
end
vim.fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
