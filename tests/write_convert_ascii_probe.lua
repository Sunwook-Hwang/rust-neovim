-- Writing with 'fileencoding' latin1, UCS-2, UTF-16 or UCS-4 converts ASCII bytes without
-- the UTF-8 length decoder (perf round 16). Compare the written bytes and messages for
-- ASCII, NUL, multibyte, overlong, invalid and truncated sequences, characters that do not
-- fit the target encoding, lines that cross the 8 KiB write buffer, and the 'bomb',
-- 'fileformat', 'endofline' and iconv branches.
local report = {}
vim.o.shortmess = vim.o.shortmess:gsub('F', '')
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local function read(name)
  local f = io.open(name, 'rb')
  if not f then return nil end
  local data = f:read('*a')
  f:close()
  return data
end
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function write_as(lines, fenc, opts)
  vim.cmd('enew!')
  vim.fn.setline(1, lines)
  vim.bo.fileencoding = fenc
  for k, v in pairs(opts or {}) do vim.bo[k] = v end
  os.remove('out.bin')
  vim.v.errmsg = ''
  local ok, out = pcall(vim.fn.execute, 'write! out.bin')
  local data = read('out.bin')
  local modified = vim.bo.modified
  vim.cmd('bwipe!')
  return {ok, (tostring(out):gsub('"[^"]*"', '"F"')), vim.v.errmsg, data and #data, data and vim.fn.sha256(data),
          data and hex(data:sub(1, 48)), data and hex(data:sub(-48)), modified}
end

local pieces = {
  ascii = 'plain ascii text', nul = 'a\nb', tab = '\tx\t', del = 'x\127y',
  latin = 'caf\195\169 na\195\175ve \195\191', two = '\206\177\206\178', three = '\230\151\165\230\156\172',
  four = '\240\159\152\128 smile', overlong = '\192\128 \193\191', surrogate = '\237\160\128',
  lone_cont = 'a\128b\191c', bad_lead = 'x\255y\254', cut_two = 'end\195', cut_three = 'end\230\151',
  cut_four = 'end\240\159\152', five = '\248\136\128\128\128', six = '\253\191\191\191\191\191',
  max_bmp = '\239\191\191', above = '\244\143\191\191',
}
local names = {}
for k in pairs(pieces) do names[#names + 1] = k end
table.sort(names)
local encodings = {'latin1', 'ucs-2', 'ucs-2le', 'utf-16', 'utf-16le', 'ucs-4', 'ucs-4le', 'cp1252', 'utf-8'}

for _, enc in ipairs(encodings) do
  for _, k in ipairs(names) do
    record(enc .. ' ' .. k, function()
      local lines = {}
      for pad = 0, 4 do lines[#lines + 1] = string.rep('x', pad) .. pieces[k] .. 'y' end
      return write_as(lines, enc)
    end)
  end
end

-- Lines that cross the 8 KiB write buffer at every offset of a multibyte character.
local long = {}
for i = 1, 40 do
  local parts = {}
  for j = 1, 300 + i do parts[#parts + 1] = (j + i) % 5 == 0 and '\230\151\165' or ((j + i) % 7 == 0 and '\240\159\152\128' or 'ab') end
  long[#long + 1] = table.concat(parts)
end
for _, enc in ipairs(encodings) do
  record(enc .. ' long lines', function() return write_as(long, enc) end)
  record(enc .. ' long ascii', function()
    local l = {}
    for i = 1, 30 do l[#l + 1] = string.rep(string.char(65 + i % 26), 1000 + i * 37) end
    return write_as(l, enc)
  end)
end

-- Option branches: byte order mark, line endings, missing final newline, empty buffer.
for _, enc in ipairs({'latin1', 'utf-16', 'ucs-2le', 'ucs-4'}) do
  record(enc .. ' bomb', function() return write_as({'bom \195\169 line', 'two'}, enc, {bomb = true}) end)
  record(enc .. ' dos', function() return write_as({'dos \195\169', 'b', ''}, enc, {fileformat = 'dos'}) end)
  record(enc .. ' mac', function() return write_as({'mac \195\169', 'b'}, enc, {fileformat = 'mac'}) end)
  record(enc .. ' noeol', function() return write_as({'noeol \195\169', 'b'}, enc, {fixeol = false, eol = false}) end)
  record(enc .. ' empty', function() return write_as({''}, enc) end)
end

-- Conversion errors report the first line that does not fit.
record('latin1 error line', function()
  local l = {}
  for i = 1, 50 do l[#l + 1] = i == 37 and 'bad \230\151\165 here' or ('line ' .. i) end
  return write_as(l, 'latin1')
end)
record('ucs-2 error line', function()
  local l = {}
  for i = 1, 50 do l[#l + 1] = i == 12 and 'bad \240\159\152\128' or ('line ' .. i) end
  return write_as(l, 'ucs-2')
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
