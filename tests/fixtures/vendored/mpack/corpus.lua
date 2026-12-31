-- Golden corpus for vendored libmpack + lmpack + msgpackdump/msgpackparse.
-- Captured once against the C-backed build (v0.1.0-experimental.21) and never
-- regenerated from the Rust port.

local function hex(s)
  return (s:gsub('.', function(c)
    return string.format('%02x', string.byte(c))
  end))
end

local function unhex(h)
  return (h:gsub('%x%x', function(cc)
    return string.char(tonumber(cc, 16))
  end))
end

local function emit(tag, val)
  io.write(tag .. ': ' .. tostring(val) .. '\n')
end

local function show_val(v)
  if v == vim.NIL then
    return 'vim.NIL'
  elseif type(v) == 'number' then
    if v ~= v then
      return 'nan'
    elseif v == math.huge then
      return 'inf'
    elseif v == -math.huge then
      return '-inf'
    elseif v == 0 and 1 / v < 0 then
      return '-0.0'
    end
    return string.format('%.17g', v)
  elseif type(v) == 'string' then
    if #v > 64 then
      return string.format('str(len=%d,head=%s,tail=%s)', #v, hex(v:sub(1, 8)), hex(v:sub(-8)))
    end
    return 'str(' .. hex(v) .. ')'
  elseif type(v) == 'table' then
    local mt = getmetatable(v)
    local is_empty_dict = (v == vim.empty_dict()) or (mt ~= nil and mt == getmetatable(vim.empty_dict()))
    local keys = {}
    for k in pairs(v) do
      keys[#keys + 1] = k
    end
    table.sort(keys, function(a, b)
      return tostring(a) < tostring(b)
    end)
    local parts = {}
    for _, k in ipairs(keys) do
      parts[#parts + 1] = tostring(k) .. '=' .. show_val(v[k])
    end
    local prefix = is_empty_dict and 'dict' or 'tbl'
    return prefix .. '{' .. table.concat(parts, ',') .. '}'
  end
  return type(v) .. '(' .. tostring(v) .. ')'
end

-- A. Integers at every encoding boundary
local int_cases = {
  { '0', 0 },
  { '127', 127 },
  { '128', 128 },
  { '255', 255 },
  { '256', 256 },
  { '65535', 65535 },
  { '65536', 65536 },
  { '2^32-1', 4294967295 },
  { '2^32', 4294967296 },
  { '-1', -1 },
  { '-32', -32 },
  { '-33', -33 },
  { '-128', -128 },
  { '-129', -129 },
  { '-32768', -32768 },
  { '-32769', -32769 },
  { '-2^31', -2147483648 },
  { '-2^31-1', -2147483649 },
  { '2^53', 9007199254740992 },
  { '-2^53', -9007199254740992 },
  { '2^53-1', 9007199254740991 },
  { '-2^53+1', -9007199254740991 },
  { '2^63', 2 ^ 63 },
  { '-2^63', -(2 ^ 63) },
}
for _, c in ipairs(int_cases) do
  local enc = vim.mpack.encode(c[2])
  local dec = vim.mpack.decode(enc)
  emit('int.' .. c[1], hex(enc) .. ' => ' .. show_val(dec))
end

-- Raw 64-bit integer msgpack decode (int64 min/max, uint64 max/high-bit)
local raw_int64 = {
  { 'int64_min', 'd38000000000000000' },
  { 'int64_max', 'd37fffffffffffffff' },
  { 'uint64_high', 'cf8000000000000000' },
  { 'uint64_max', 'cfffffffffffffffff' },
}
for _, c in ipairs(raw_int64) do
  local dec = vim.mpack.decode(unhex(c[2]))
  emit('raw64.' .. c[1], c[2] .. ' => ' .. show_val(dec))
end

-- B. Floats
local float_cases = {
  { '0.5', 0.5 },
  { '-0.0', -0.0 },
  { '1e308', 1e308 },
  { '-1e308', -1e308 },
  { 'nan', 0 / 0 },
  { 'inf', 1 / 0 },
  { '-inf', -1 / 0 },
}
for _, c in ipairs(float_cases) do
  local enc = vim.mpack.encode(c[2])
  local dec = vim.mpack.decode(enc)
  emit('float.' .. c[1], hex(enc) .. ' => ' .. show_val(dec))
end
-- Also decode float32 (0xca)
emit('float32.1.5', show_val(vim.mpack.decode(unhex('ca3fc00000'))))

-- C. Strings and binary at length boundaries
local str_lens = { 0, 1, 20, 25, 31, 32, 255, 256, 65535, 65536 }
for _, n in ipairs(str_lens) do
  local s = string.rep('a', n)
  local enc = vim.mpack.encode(s)
  local dec = vim.mpack.decode(enc)
  local hdr_len = #enc - n
  emit('str.' .. n, string.format('hdr=%s total=%d ok=%s', hex(enc:sub(1, hdr_len)), #enc, tostring(dec == s)))
end
-- Dict keys length 20..31 (#32784 fixstr)
for n = 20, 31 do
  local k = string.rep('x', n)
  local enc = vim.mpack.encode({ [k] = 1 })
  emit('dictkey.' .. n, hex(enc:sub(1, 3)) .. ' len=' .. #enc)
end
-- Raw bin8 / bin16 / bin32 decode
for _, b in ipairs({
  { 'bin8_31', 'c41f' .. string.rep('62', 31) },
  { 'bin8_255', 'c4ff' .. string.rep('62', 255) },
  { 'bin16_256', 'c50100' .. string.rep('63', 256) },
}) do
  local dec = vim.mpack.decode(unhex(b[2]))
  emit('bin.' .. b[1], string.format('type=%s len=%d', type(dec), #dec))
end

-- D. Ext types (custom ext packer & unpacker across fixext1/2/4/8/16 and ext8)
local ext_packer = vim.mpack.Packer({
  ext = {
    [1] = function(o)
      return o.data
    end,
    [7] = function(o)
      return o.data
    end,
  },
})
local ext_unpacker = vim.mpack.Unpacker({
  ext = {
    [1] = function(c, s)
      return { ext_code = c, payload = s }
    end,
    [7] = function(c, s)
      return { ext_code = c, payload = s }
    end,
  },
})
for _, e in ipairs({
  { 'fixext1', 'd401aa' },
  { 'fixext2', 'd501aabb' },
  { 'fixext4', 'd601aabbccdd' },
  { 'fixext8', 'd7010102030405060708' },
  { 'fixext16', 'd807' .. string.rep('11', 16) },
  { 'ext8_3', 'c70307616263' },
  { 'ext_unknown', 'd409ff' },
}) do
  local val = ext_unpacker(unhex(e[2]))
  emit('ext.' .. e[1], show_val(val))
end
-- Encode with Packer.ext via metatable
local ExtMT = {}
local ext_p2 = vim.mpack.Packer({
  ext = {
    [ExtMT] = function(o)
      return 3, o.v
    end,
  },
})
local ext_obj = setmetatable({ v = 'hi!' }, ExtMT)
emit('ext.pack_mt', hex(ext_p2(ext_obj)))

-- E. Nested arrays and maps (30 deep valid + 100 deep depth-limit error)
local arr30 = 42
for _ = 1, 30 do
  arr30 = { arr30 }
end
local enc_a30 = vim.mpack.encode(arr30)
local dec_a30 = vim.mpack.decode(enc_a30)
local cur = dec_a30
for _ = 1, 30 do
  cur = cur[1]
end
emit('nest.arr30', string.format('len=%d head=%s leaf=%s', #enc_a30, hex(enc_a30:sub(1, 8)), tostring(cur)))

local map30 = 'leaf'
for _ = 1, 30 do
  map30 = { k = map30 }
end
local enc_m30 = vim.mpack.encode(map30)
local dec_m30 = vim.mpack.decode(enc_m30)
cur = dec_m30
for _ = 1, 30 do
  cur = cur.k
end
emit('nest.map30', string.format('len=%d head=%s leaf=%s', #enc_m30, hex(enc_m30:sub(1, 8)), tostring(cur)))

local arr100 = 42
for _ = 1, 100 do
  arr100 = { arr100 }
end
local ok_a100, err_a100 = pcall(vim.mpack.encode, arr100)
emit('nest.arr100_err', string.format('ok=%s err=%s', tostring(ok_a100), tostring(err_a100)))

local map100 = 'leaf'
for _ = 1, 100 do
  map100 = { k = map100 }
end
local ok_m100, err_m100 = pcall(vim.mpack.encode, map100)
emit('nest.map100_err', string.format('ok=%s err=%s', tostring(ok_m100), tostring(err_m100)))

-- F. vim.NIL, vim.empty_dict(), empty tables
for _, c in ipairs({
  { 'nil', vim.NIL },
  { 'empty_tbl', {} },
  { 'empty_dict', vim.empty_dict() },
  { 'mixed_nil', { 33, vim.NIL, 77 } },
  { 'mixed_empty', { {}, 'foo', vim.empty_dict() } },
  { 'bools', { true, false } },
}) do
  local enc = vim.mpack.encode(c[2])
  local dec = vim.mpack.decode(enc)
  emit('special.' .. c[1], hex(enc) .. ' => ' .. show_val(dec))
end

-- G. Unpacker streaming (1 byte at a time vs unsplit)
local stream_items = { 1, 'hello', { a = 2, b = vim.NIL }, -500, { 10, 20, 30 } }
local stream_bytes = ''
for _, item in ipairs(stream_items) do
  stream_bytes = stream_bytes .. vim.mpack.encode(item)
end
local u_unsplit = vim.mpack.Unpacker()
local pos = 1
local out_unsplit = {}
while pos <= #stream_bytes do
  local v
  v, pos = u_unsplit(stream_bytes, pos)
  out_unsplit[#out_unsplit + 1] = show_val(v)
end
local u_byte = vim.mpack.Unpacker()
local out_byte = {}
for i = 1, #stream_bytes do
  local v = u_byte(stream_bytes:sub(i, i))
  if v ~= nil then
    out_byte[#out_byte + 1] = show_val(v)
  end
end
emit('stream.unsplit', table.concat(out_unsplit, ' | '))
emit('stream.byte', table.concat(out_byte, ' | '))
emit('stream.equal', tostring(table.concat(out_unsplit, '|') == table.concat(out_byte, '|')))

-- H. Session RPC (request, response ok, response err, notification; unsplit & 1-byte split)
local pack = vim.mpack.Packer()
local client = vim.mpack.Session({ unpack = vim.mpack.Unpacker() })
local server = vim.mpack.Session({ unpack = vim.mpack.Unpacker() })
local req1 = client:request('cb_echo') .. pack('echo') .. pack({ 1, 'two', vim.NIL })
emit('rpc.req1_hex', hex(req1))
local rtype, rid, rmethod, rargs, rpos = server:receive(req1)
emit('rpc.srv_recv_req1', string.format('%s id=%s m=%s a=%s pos=%s', tostring(rtype), tostring(rid), show_val(rmethod), show_val(rargs), tostring(rpos)))

-- Feed a request 1 byte at a time into server
local req2 = client:request('cb_add') .. pack('add') .. pack({ 3, 4 })
local stype, sid, smethod, sargs
for i = 1, #req2 do
  local t, id, m, a = server:receive(req2:sub(i, i))
  if t ~= nil then
    stype, sid, smethod, sargs = t, id, m, a
  end
end
emit('rpc.split_req', string.format('%s id=%s m=%s a=%s', tostring(stype), tostring(sid), show_val(smethod), show_val(sargs)))

local ok_reply = server:reply(sid) .. pack(vim.NIL) .. pack(7)
emit('rpc.ok_reply_hex', hex(ok_reply))
local ctype, cdata, cerr, cres = client:receive(ok_reply)
emit('rpc.cli_recv_ok', string.format('%s data=%s err=%s res=%s', tostring(ctype), show_val(cdata), show_val(cerr), show_val(cres)))

local err_reply = server:reply(rid) .. pack('boom') .. pack(vim.NIL)
emit('rpc.err_reply_hex', hex(err_reply))
local etype, edata, eerr, eres = client:receive(err_reply)
emit('rpc.cli_recv_err', string.format('%s data=%s err=%s res=%s', tostring(etype), show_val(edata), show_val(eerr), show_val(eres)))

local notif = client:notify() .. pack('ping') .. pack({ 'pong' })
emit('rpc.notif_hex', hex(notif))
local ntype, nmethod, nargs = server:receive(notif)
emit('rpc.srv_recv_notif', string.format('%s m=%s a=%s', tostring(ntype), show_val(nmethod), show_val(nargs)))

-- I. Decode error texts for truncated and invalid inputs
for _, bad in ipairs({
  { 'empty', '' },
  { 'trunc_str8_hdr', 'd9' },
  { 'trunc_str8_body', 'd905616263' },
  { 'trunc_arr', '9201' },
  { 'trunc_uint8', 'cc' },
  { 'trunc_int64', 'd30102' },
  { 'reserved_c1', 'c1' },
}) do
  local ok, err = pcall(vim.mpack.decode, unhex(bad[2]))
  emit('err.' .. bad[1], string.format('ok=%s err=%s', tostring(ok), tostring(err)))
end

-- J. Vimscript msgpackdump() / msgpackparse() (value/decode/msgpack.rs)
local vim_cases = {
  { 'ints', { 0, 127, 128, -1, -32, -33, -128, -129, -32768, -32769, -2147483648, 2147483647, 2147483648, -2147483649 } },
  { 'floats', { 0.5, -0.0, 1e308 } },
  { 'strings_empty', { '', 'hello', '한글🙂', {}, vim.empty_dict() } },
  { 'bools_nil', { true, false, vim.NIL } },
}
for _, vc in ipairs(vim_cases) do
  local chunks = vim.fn.msgpackdump(vc[2])
  local parsed = vim.fn.msgpackparse(chunks)
  emit('vim_mpack.' .. vc[1], hex(table.concat(chunks, '\n')) .. ' => ' .. show_val(parsed))
end
-- Special dicts via Vimscript (v:msgpack_types)
vim.cmd([=[
  let s:int = {'_TYPE': v:msgpack_types.integer, '_VAL': [1, 2, 0, 0]}
  let s:ext = {'_TYPE': v:msgpack_types.ext, '_VAL': [5, ['abc', 'def']]}
  let s:bin = {'_TYPE': v:msgpack_types.string, '_VAL': ['hi', 'there']}
  let s:dumped = msgpackdump([s:int, s:ext, s:bin])
  let s:parsed = msgpackparse(s:dumped)
  let g:w2_mpack_special = [join(s:dumped, "\n"), string(s:parsed)]
]=])
local special_res = vim.g.w2_mpack_special
emit('vim_mpack.special', hex(special_res[1]) .. ' => ' .. special_res[2])

-- msgpackparse error on truncated input
local ok_vp, err_vp = pcall(vim.fn.msgpackparse, { unhex('d9056162') })
emit('vim_mpack.err_trunc', string.format('ok=%s err=%s', tostring(ok_vp), tostring(err_vp)))
