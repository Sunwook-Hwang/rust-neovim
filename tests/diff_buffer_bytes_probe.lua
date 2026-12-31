local ffi = require('ffi')
ffi.cdef[[
typedef struct { unsigned char *data; int size; } File;
void *buflist_findnr(int);
bool reovim_diff_write_buffer(void *, File *, int, int, bool);
int oracle_buffer_bytes(void *, File *, int, int, bool);
void xfree(void *);
]]
local native = vim.v.progpath:find('/baseline/', 1, true)
local lib = native and ffi.load(assert(vim.env.REOVIM_BUFFER_ORACLE)) or ffi.C
local serialize = native and lib.oracle_buffer_bytes or lib.reovim_diff_write_buffer
local rows = {}
local function compare(lines)
  vim.cmd.enew({ bang = true })
  if lines then vim.api.nvim_buf_set_lines(0, 0, -1, false, lines) end
  local buf = ffi.C.buflist_findnr(vim.api.nvim_get_current_buf())
  local n = vim.api.nvim_buf_line_count(0)
  for _, fold in ipairs({ false, true }) do
    for start = 1, n + 1 do
      for _, finish in ipairs({ 0, start - 1, math.min(start, n), n, -1 }) do
        local out = ffi.new('File[1]')
        local ok = serialize(buf, out, start, finish, fold)
        assert(ok == true or ok == 1)
        local bytes = out[0].data ~= nil and ffi.string(out[0].data, out[0].size) or ''
        local hex = bytes:gsub('.', function(c) return string.format('%02x', c:byte()) end)
        rows[#rows + 1] = { start, finish, fold, out[0].size, out[0].data ~= nil, hex }
        ffi.C.xfree(out[0].data)
      end
    end
  end
end
compare(nil)
compare({ '' })
compare({ 'ABC', 'a\0B', '', 'end' })
compare({ 'ÅÅÁÄ', 'ßİΣ', 'Á́', '가가', '👩‍💻', 'لَا' })
compare({ '\255X\128', '\192\175', 'A\226\130', '\0́a' })
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
