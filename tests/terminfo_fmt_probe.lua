local ffi = require('ffi')
ffi.cdef[[
typedef struct { long num; const char *string; } TPVAR;
size_t terminfo_fmt(char *, char *, const char *, TPVAR[9]);
]]

local cases = {}
local function check(format, first, second, size)
  local buf = ffi.new('uint8_t[?]', size + 2)
  ffi.fill(buf, size + 2, 0xa5)
  local params = ffi.new('TPVAR[9]')
  for i = 0, 8 do params[i].num = i + 1 end
  params[0].num, params[1].num = first, second
  params[0].string, params[1].string = 'abc', 'πx'
  local start = ffi.cast('char *', buf) + 1
  local len = tonumber(ffi.C.terminfo_fmt(start, start + size, format, params))
  assert(buf[0] == 0xa5 and buf[size + 1] == 0xa5)
  -- Include the bytes written before a short-buffer error and any printf NUL.
  local used = ffi.string(start, size):gsub('\165+$', '')
  local hex = used:gsub('.', function(c) return string.format('%02x', c:byte()) end)
  cases[#cases + 1] = { len, hex, tonumber(params[0].num), tonumber(params[1].num) }
end

local formats = {
  '', 'literal', '%%', '%4%', '%zabc', '%p0%pA', '%10001d', '%2..4d',
  '%i%p1%d,%p2%d%i', '%p1%c', '%c', '%p2%4c', "%'A'%c", "%'Zjunk'%d",
  '%{}%d', '%{12junk}%d', '%{123', '%p1%Pa%ga%d', '%p1%PZ%gZ%x',
  '%P!%g!', '%p9%d', '%p1%s', '%p2%:-9.2s', '%p3%s', '%s', '%l%d', '%p2%l%d',
  '%p1%#x/%p1%#X/%p1%#o', '%p1%: 012.5d', '%p1%:-12d', '%p1%.0d', '%p1%25.26d',
  '%p1%~%d', '%p1%!%d', '%?%p1%tT%eF%;.', '%?%p1%tT%e%?%p2%tN%eZ%;%;.',
  '%?%p1%t%?%p2%tTT%eTF%;%eF%;', '%?%p1%tA%e%%%;',
  ('%p1'):rep(20) .. '%c', ('%p1'):rep(21) .. '%c', 'pre' .. ('%{1}'):rep(21),
}
for op in ('+-*/mAO&|^=<>'):gmatch('.') do
  formats[#formats + 1] = '%p1%p2%' .. op .. '%d'
end
for _, fmt in ipairs(formats) do
  for _, args in ipairs({ { 0, 0 }, { 1, 0 }, { -19, 4 }, { 27, -3 }, { 256, 15 } }) do
    for _, cap in ipairs({ 0, 1, 2, 4, 6, 22, 23, 24, 27, 64, 128 }) do
      check(fmt, args[1], args[2], cap)
    end
  end
end

if ffi.sizeof('long') > 4 then
  for _, n in ipairs({ 4294967297, -4294967297 }) do
    check('%p1%d %p1%#o %p1%#x', n, 0, 128)
  end
end

-- Run every capability in all built-in terminal families through the same ABI.
local count = 0
local defs = vim.env.VIMRUNTIME .. '/../src/nvim/tui/terminfo_enum_defs.h'
for line in io.lines(defs) do
  if line:match('^  kTerm_[%w_]+,') then count = count + 1 end
end
assert(count > 0)
ffi.cdef(([[
typedef struct {
  bool bce, has_Tc_or_RGB, Su;
  int max_colors, lines, columns;
  const char *defs[%d];
} TerminfoPrefix;
const TerminfoPrefix *terminfo_from_builtin(const char *, char **);
]]):format(count))
for _, name in ipairs({
  'ansi', 'ghostty', 'xterm', 'screen', 'tmux', 'rxvt', 'putty', 'linux', 'interix',
  'iterm', 'st', 'vte', 'cygwin', 'win32con', 'conemu', 'vtpcon',
}) do
  local entry = ffi.C.terminfo_from_builtin(name, ffi.new('char *[1]'))
  for i = 0, count - 1 do
    if entry.defs[i] ~= nil then
      for _, n in ipairs({ 0, 7, 15, 255 }) do check(entry.defs[i], n, n, 256) end
    end
  end
end
vim.fn.writefile({ vim.json.encode(cases) }, assert(vim.env.REOVIM_REPORT))
