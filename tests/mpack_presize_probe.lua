-- msgpack decode with untrusted container lengths: Lua heap growth and honest round trips.
-- Prints one JSON object.
local out = { heap_kb = {}, honest = {} }
local function heap_growth(f)
  collectgarbage('collect')
  collectgarbage('stop')
  local before = collectgarbage('count')
  local ok, err = pcall(f)
  local grown = collectgarbage('count') - before
  collectgarbage('restart')
  collectgarbage('collect')
  return grown, ok, err
end
local array32 = '\221\0\1\0\0' -- array32 header claiming 65536 elements
local map32 = '\223\0\1\0\0' -- map32 header claiming 65536 entries
local cases = {
  decode_array_31 = function() return vim.mpack.decode(array32:rep(31) .. '\192') end,
  decode_map_31 = function() return vim.mpack.decode(map32:rep(31) .. '\192') end,
  unpacker_array_200 = function() return vim.mpack.Unpacker()(array32:rep(200)) end,
  unpacker_map_200 = function() return vim.mpack.Unpacker()(map32:rep(200)) end,
  -- Lying headers after a 1 MiB string: the string's bytes must not pay for their pre-size.
  decode_map_after_string = function()
    return vim.mpack.decode('\146\219\0\16\0\0' .. ('x'):rep(1048576) .. map32:rep(31) .. '\192')
  end,
}
for _, name in ipairs({ 'decode_array_31', 'decode_map_31', 'unpacker_array_200', 'unpacker_map_200', 'decode_map_after_string' }) do
  local grown, ok = heap_growth(cases[name])
  out.heap_kb[name] = { kb = math.floor(grown), ok = ok }
end
-- Honest data decodes the same, including large and nested containers.
local big = {}
for i = 1, 70000 do big[i] = i end
local map = {}
for i = 1, 5000 do map['k' .. i] = { i, 'v' .. i } end
local values = { {}, { 1, 2, 3 }, { a = 1, b = { 1, { 2, { 3 } } } }, big, map, vim.NIL, { [1] = 'x', y = true } }
for i, v in ipairs(values) do
  local enc = vim.mpack.encode(v)
  local dec = vim.mpack.decode(enc)
  out.honest[i] = { bytes = #enc, same = vim.deep_equal(v, dec) }
end
-- Streaming the same bytes one at a time keeps the result.
local enc = vim.mpack.encode({ a = { 1, 2, 3 }, b = 'str' })
local u = vim.mpack.Unpacker()
local res, pos = nil, 1
for i = 1, #enc do
  local r, p = u(enc:sub(1, i), pos)
  if p and p > pos then res, pos = r, p end
end
out.streamed = vim.deep_equal(res, { a = { 1, 2, 3 }, b = 'str' })
-- pairs() order of decoded arrays matches upstream. (Map order is not compared: LuaJIT
-- randomizes string hashing per process, so it differs between two upstream runs too.)
local function key_order(make, count)
  local rows = {}
  for n = 1, count do
    local t = vim.mpack.decode(vim.mpack.encode(make(n)))
    local ks = {}
    for k in pairs(t) do ks[#ks + 1] = tostring(k) end
    rows[#rows + 1] = table.concat(ks, ',')
  end
  return vim.fn.sha256(table.concat(rows, ';'))
end
out.honest[#out.honest + 1] = { array_pairs_order = key_order(function(n)
  local a = {}
  for i = 1, n do a[i] = i end
  return a
end, 300) }
io.stdout:write(vim.json.encode(out))
