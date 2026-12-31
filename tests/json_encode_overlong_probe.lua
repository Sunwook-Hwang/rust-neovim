-- json_encode() of strings holding overlong UTF-8 sequences. The C encoder
-- steps one byte after a sequence that decodes to NUL and then rejects the
-- stray trail byte (E474); for other overlong forms its output pass advances
-- by the length of the decoded character rather than of the sequence.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local sequences = {}
for _, lead in ipairs({0xc0, 0xc1, 0xc2, 0xdf}) do
  for _, trail in ipairs({0x80, 0x81, 0x8a, 0xa2, 0xaf, 0xbf}) do sequences[#sequences + 1] = string.char(lead, trail) end
end
for _, second in ipairs({0x80, 0x81, 0x9f, 0xa0}) do
  for _, third in ipairs({0x80, 0xaf, 0xbf}) do sequences[#sequences + 1] = string.char(0xe0, second, third) end
end
for _, second in ipairs({0x80, 0x8f, 0x90}) do
  for _, tail in ipairs({'\128\128', '\128\175', '\191\191'}) do sequences[#sequences + 1] = string.char(0xf0, second) .. tail end
end
for _, s in ipairs({'\248\128\128\128\128', '\248\128\128\128\175', '\248\136\128\128\128', '\252\128\128\128\128\128', '\252\128\128\128\128\175',
                    '\252\132\128\128\128\128', '\237\160\128', '\237\191\191', '\244\143\191\191', '\244\144\128\128', '\128', '\191', '\192', '\224\128', '\255',
                    'é', '\226\130\172', '\240\159\152\128', '\127', '\194\128', '\1', 'plain'}) do sequences[#sequences + 1] = s end
local contexts = {
  function(s) return s end, function(s) return 'a' .. s end, function(s) return s .. 'b' end, function(s) return 'a' .. s .. 'b' end,
  function(s) return s .. s end, function(s) return s .. '"' end, function(s) return s .. '\n' .. s .. 'é' end, function(s) return s .. '\226\130\172' end,
}
local function encode(value)
  vim.v.errmsg = ''
  local result = {pcall(vim.fn.json_encode, value)}
  return {result, vim.v.errmsg}
end
for _, sequence in ipairs(sequences) do
  for index, context in ipairs(contexts) do
    local text = context(sequence)
    record(('%s context %d'):format(hex(sequence), index), function()
      return {encode(text), encode({text}), encode({[text] = 1}), encode({key = text}), encode({'x', {text, 'y'}})}
    end)
  end
end
local state = 20231123
local function random(n)
  state = (state * 1103515245 + 12345) % 2147483648
  return math.floor(state / 65536) % n
end
local bytes = {0xc0, 0xc1, 0xe0, 0xf0, 0xf8, 0xfc, 0x80, 0x80, 0x81, 0x9f, 0xaf, 0xbf, 0xc2, 0xed, 0xf4, 0x61, 0x22, 0x0a, 0x7f, 0x8f, 0x90, 0xa0}
for case = 1, 600 do
  local parts = {}
  for i = 1, 1 + random(6) do parts[i] = string.char(bytes[1 + random(#bytes)]) end
  local text = table.concat(parts)
  record('random ' .. case .. ' ' .. hex(text), function() return encode(text) end)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
