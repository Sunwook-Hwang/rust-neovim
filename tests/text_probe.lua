-- Deterministic real API coverage for the text-core batch, including malformed bytes.
local report = {}
local function add(value)
  if type(value) == 'string' then
    value = value:gsub('.', function(c) return ('%02x'):format(c:byte()) end)
  end
  report[#report + 1] = value
end
local function call(fn, ...)
  local ok, value = pcall(fn, ...)
  add(ok)
  if ok then add(value) end
end
local numbers = {'', '-', '0', '0128', '0x', '0xF', '-0o177', "0b101'101", "123'",
  '-9223372036854775809', '18446744073709551615', '18446744073709551616',
  ('9'):rep(100), "0XAB'CD", '15a', '12\255', '0\255', "0o7'8"}
for _, value in ipairs(numbers) do
  for _, base in ipairs({2,8,10,16}) do
    call(vim.fn.str2nr, value, base, false)
    call(vim.fn.str2nr, value, base, true)
  end
end
local strings = {'', 'á̈', '👨‍👩‍👧‍👦', '한글🙂é', 'لا', 'لآ', '\195\131', '\237\160\128',
  '\192\128', '\128\254X', '\248\136\128\128\128', 'a/́b', 'a\\b$ c\t', 'ΣΊΓΜΑßİ'}
local seed = 713297
for _ = 1, 300 do
  local chars = {}
  for i = 1, 24 do
    seed = (seed * 1664525 + 1013904223) % 4294967296
    chars[i] = string.char(1 + (math.floor(seed / 65536) % 255))
  end
  strings[#strings+1] = table.concat(chars)
end
for mode = 0, 3 do
  vim.o.arabicshape = mode%2==0
  vim.o.termbidi = mode>=2
  for _, text in ipairs(strings) do
    call(vim.fn.reverse, text)
    call(vim.fn.strchars, text)
    call(vim.fn.strutf16len, text)
    call(vim.fn.keytrans, text)
    call(vim.fn.escape, text, 'abc $\\\'"')
    call(vim.fn.escape, text, '\194\128\195\191')
    call(vim.fn.escape, text, '\128\255')
    call(vim.fn.fnameescape, text)
    for _, len in ipairs({1,2,3}) do call(vim.fn.pathshorten, text, len) end
    for i=0,#text do
      call(vim.fn.charidx,text,i)
      call(vim.fn.byteidx,text,i)
      call(vim.fn.byteidxcomp,text,i)
    end
  end
end
for _, format in ipairs({'%d', '%016x', '%+020.5f', '%-18s', '%2$s %1$d', '%.*s', '%llx', '%z', '%1048577s'}) do
  call(vim.fn.printf, format, 123, '한글🙂')
end
local file=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'))
file:write(vim.json.encode(report));file:close()
vim.cmd('qa!')
