-- The text functions of vim.uv with every kind of broken text, and the size that os_getenv() is given.
local uv = vim.uv
local function clean(e)
  return (tostring(e):gsub('0x%x+', '0x'))
end
local function hex(s)
  return type(s) == 'string' and s:gsub('.', function(c)
    return ('%02x'):format(c:byte())
  end) or s
end
local function show(...)
  local t = {}
  for i = 1, select('#', ...) do
    local v = select(i, ...)
    t[i] = type(v) == 'userdata' and clean(v)
      or type(v) == 'string' and vim.inspect(clean(v))
      or clean(vim.inspect(v))
  end
  return table.concat(t, ' ')
end
local seed = 3
local function rnd(n)
  seed = (seed * 16807) % 2147483647
  return seed % n + 1
end
function C.text()
  local lead = {
    0x00,
    0x41,
    0x7f,
    0x80,
    0xbf,
    0xc0,
    0xc1,
    0xc2,
    0xdf,
    0xe0,
    0xed,
    0xef,
    0xf0,
    0xf1,
    0xf4,
    0xf5,
    0xf7,
    0xf8,
    0xff,
  }
  local next_ = { 0x00, 0x41, 0x7f, 0x80, 0x8f, 0x90, 0x9f, 0xa0, 0xaf, 0xbf, 0xc2, 0xff }
  local n = 0
  local function ask(s)
    local a = { pcall(uv.wtf8_length_as_utf16, s) }
    local b = { pcall(uv.wtf8_to_utf16, s) }
    b[2] = b[1] and hex(b[2]) or clean(b[2])
    put(hex(s), show(unpack(a, 1, 4)), show(unpack(b, 1, 4)))
    local c = { pcall(uv.utf16_length_as_wtf8, s) }
    local d = { pcall(uv.utf16_to_wtf8, s) }
    d[2] = d[1] and hex(d[2]) or clean(d[2])
    put(show(unpack(c, 1, 4)), show(unpack(d, 1, 4)))
  end
  ask('')
  for _, a in ipairs(lead) do
    ask(string.char(a))
    for _, b in ipairs(next_) do
      ask(string.char(a, b))
      for _, c in ipairs({ 0x41, 0x80, 0xaf, 0xbf }) do
        ask(string.char(a, b, c))
        ask(string.char(a, b, c, 0x80))
        ask(string.char(a, b, c, 0xbf, 0x42))
      end
    end
  end
  local units =
    { 0, 0x41, 0x7f, 0x80, 0x7ff, 0x800, 0xd7ff, 0xd800, 0xdbff, 0xdc00, 0xdfff, 0xe000, 0xffff }
  for _ = 1, 600 do
    local t = {}
    for i = 1, rnd(6) do
      local u = units[rnd(#units)]
      t[i] = string.char(u % 256, math.floor(u / 256))
    end
    if rnd(6) == 1 then
      t[#t + 1] = 'x'
    end
    ask(table.concat(t))
  end
end
function C.env()
  vim.env.UVQ = 'abc'
  vim.env.UVE = ''
  for _, n in ipairs({ 'UVQ', 'UVE', 'NOPE', '', 'UVQ\0x', 'A=B' }) do
    for _, s in ipairs({
      -5,
      -1,
      0,
      1,
      2,
      3,
      4,
      5,
      1e15,
      2 ^ 53,
      2 ^ 62,
      2 ^ 63,
      2 ^ 64,
      1e300,
      -1e300,
      0.5,
      3.9,
      0 / 0,
      1 / 0,
      '4',
      true,
    }) do
      put(n, s, show(pcall(uv.os_getenv, n, s)))
    end
  end
end
