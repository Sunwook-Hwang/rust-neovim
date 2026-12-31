-- File reading checks UTF-8 validity with one Rust scan per run of valid text (perf round 2).
-- Compare what :edit and :read produce for valid, invalid, truncated and legacy byte
-- sequences, at every alignment and across the 64 KiB read boundaries, with the
-- encoding fallback, ++enc/++bad and 'binary' branches.
local report = {}
-- Keep the file message, which names the first illegal byte's line.
vim.o.shortmess = vim.o.shortmess:gsub('F', '')
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local function write(name, bytes)
  local f = assert(io.open(name, 'wb'))
  f:write(bytes)
  f:close()
end
local function state()
  local lines = vim.api.nvim_buf_get_lines(0, 0, -1, false)
  return {vim.fn.sha256(table.concat(lines, '\n')), #lines, vim.bo.fileencoding, vim.bo.bomb, vim.bo.endofline,
          vim.bo.fileformat, lines[1] and lines[1]:sub(1, 40), lines[#lines] and lines[#lines]:sub(-40)}
end
local function edit(cmd)
  local out = vim.fn.execute(cmd)
  local s = state()
  s[#s + 1] = out:gsub('"[^"]*"', '"F"')
  return s
end

local sequences = {
  ascii = 'abc', two = '\195\169', three = '\230\151\165', four = '\240\159\152\128',
  five = '\248\136\128\128\128', six = '\253\191\191\191\191\191', overlong = '\192\128',
  surrogate = '\237\160\128', nul = '\0', tab = '\t',
}
local invalid = {
  lone_cont = '\128', bad_lead = '\255', fe = '\254', cut_two = '\195', cut_three = '\230\151',
  bad_cont = '\230X\165', cut_four = '\240\159\152', cut_six = '\253\191\191\191\191',
}
local names = {}
for k in pairs(sequences) do names[#names + 1] = k end
table.sort(names)
local bad_names = {}
for k in pairs(invalid) do bad_names[#bad_names + 1] = k end
table.sort(bad_names)

-- Small files: each sequence at alignments 0..9, alone and followed by text.
for _, k in ipairs(names) do
  record('valid ' .. k, function()
    local parts = {}
    for pad = 0, 9 do parts[#parts + 1] = string.rep('x', pad) .. sequences[k] .. 'y' .. sequences[k] end
    write('v.txt', table.concat(parts, '\n') .. '\n')
    return edit('edit! v.txt')
  end)
end
for _, k in ipairs(bad_names) do
  for _, tail in ipairs({'', 'z\n', '\n\195\169\n'}) do
    record('invalid ' .. k .. ' tail ' .. #tail, function()
      write('b.txt', 'ok \230\151\165 line\n' .. string.rep('a', 7) .. invalid[k] .. tail)
      return {edit('edit! b.txt'), edit('edit! ++enc=utf-8 b.txt'), edit('edit! ++enc=utf-8 ++bad=keep b.txt'),
              edit('edit! ++enc=utf-8 ++bad=drop b.txt'), edit('edit! ++enc=utf-8 ++bad=? b.txt'),
              edit('edit! ++bin b.txt')}
    end)
  end
end

-- Large files: multibyte text that crosses every read boundary at shifting offsets.
local big = {}
local pieces = {'a', '\195\169', '\230\151\165', '\240\159\152\128', ' ', 'word', '\248\136\128\128\128'}
local n = 0
for i = 1, 60000 do
  local line = {}
  for j = 1, (i * 7) % 23 do line[#line + 1] = pieces[(i + j) % #pieces + 1] end
  big[#big + 1] = table.concat(line)
  n = n + 1
end
local text = table.concat(big, '\n') .. '\n'
record('large valid', function()
  write('big.txt', text)
  return edit('edit! big.txt')
end)
for _, at in ipairs({1, 65535, 65536, 65537, 200000, #text - 1}) do
  record('large invalid at ' .. at, function()
    write('bigbad.txt', text:sub(1, at - 1) .. '\255' .. text:sub(at + 1))
    return {edit('edit! bigbad.txt'), edit('edit! ++enc=utf-8 ++bad=drop bigbad.txt')}
  end)
end
for _, cut in ipairs({1, 2, 3}) do
  record('large truncated end ' .. cut, function()
    write('bigcut.txt', text .. string.sub('\240\159\152\128', 1, cut))
    return {edit('edit! bigcut.txt'), edit('edit! ++enc=utf-8 bigcut.txt')}
  end)
end
record('bom and read', function()
  write('bom.txt', '\239\187\191\230\151\165 bom\n')
  local a = edit('edit! bom.txt')
  vim.cmd('enew!')
  vim.fn.execute('read big.txt')
  return {a, state()}
end)
record('fileencodings latin1 first', function()
  vim.o.fileencodings = 'utf-8,latin1'
  write('l.txt', 'caf\233 \230\151\165\n')
  local a = edit('edit! l.txt')
  vim.o.fileencodings = 'ucs-bom,utf-8,default,latin1'
  return a
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
