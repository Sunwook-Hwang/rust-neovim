-- Golden corpus for vendored lua-cjson → Rust port (Task 2).
-- Captured once against the .21 (5ae20f9b) C-backed binary and replayed
-- verbatim by tests/port_cjson_verify.py.

local function hex_bytes(s)
  local out = {}
  for i = 1, #s do
    out[i] = string.format('%02x', string.byte(s, i))
  end
  return table.concat(out)
end

local function is_neg_zero(n)
  return n == 0 and (1 / n) < 0
end

local function canon(v)
  local t = type(v)
  if v == vim.NIL then
    return 'NIL'
  elseif t == 'nil' then
    return 'nil'
  elseif t == 'boolean' then
    return v and 'true' or 'false'
  elseif t == 'number' then
    if v ~= v then
      return 'num:nan'
    elseif v == math.huge then
      return 'num:inf'
    elseif v == -math.huge then
      return 'num:-inf'
    elseif is_neg_zero(v) then
      return 'num:-0.0'
    else
      return string.format('num:%.17g', v)
    end
  elseif t == 'string' then
    return 'str:' .. #v .. ':' .. hex_bytes(v)
  elseif t == 'table' then
    local keys = {}
    for k in pairs(v) do
      keys[#keys + 1] = k
    end
    table.sort(keys, function(a, b)
      local ta, tb = type(a), type(b)
      if ta ~= tb then
        return ta < tb
      end
      return a < b
    end)
    local parts = {}
    for _, k in ipairs(keys) do
      parts[#parts + 1] = canon(k) .. '=' .. canon(v[k])
    end
    return '{' .. table.concat(parts, ',') .. '}'
  else
    return t
  end
end

local function strip_loc(err)
  local s = tostring(err)
  -- Strip Lua file:line prefix if present (e.g. ".../corpus.lua:123: msg")
  return (s:gsub('^[^:]+:%d+: ', ''))
end

local function emit(tag, val)
  io.write(tag, '\t', val, '\n')
end

local function run_encode(tag, val, opts)
  local ok, res
  if opts == '__NO_OPT__' then
    ok, res = pcall(vim.json.encode, val)
  else
    ok, res = pcall(vim.json.encode, val, opts)
  end
  if ok then
    emit('enc:' .. tag, 'OK\t' .. #res .. '\t' .. hex_bytes(res) .. '\t' .. res:gsub('[^%g ]', '?'))
  else
    emit('enc:' .. tag, 'ERR\t' .. strip_loc(res))
  end
end

local function run_decode(tag, s, opts)
  local ok, res
  if opts == '__NO_OPT__' then
    ok, res = pcall(vim.json.decode, s)
  else
    ok, res = pcall(vim.json.decode, s, opts)
  end
  if ok then
    emit('dec:' .. tag, 'OK\t' .. canon(res))
  else
    emit('dec:' .. tag, 'ERR\t' .. strip_loc(res))
  end
end

-- 1. Module metadata
emit('meta:name', tostring(vim.json._NAME))
emit('meta:version', tostring(vim.json._VERSION))
emit('meta:new_type', type(vim.json.new))
local fresh = vim.json.new()
emit('meta:fresh_encode', fresh.encode({ 1, 2 }))
emit('meta:fresh_decode', canon(fresh.decode('[1,2]')))

-- 2. Floats needing 14-16 significant digits, 1e300, -0.0, 2^53 +/- 1
local float_cases = {
  { 'zero', 0 },
  { 'neg_zero', -0.0 },
  { 'int_pos', 100000 },
  { 'int_neg', -100000 },
  { 'half', 0.5 },
  { 'neg_half', -10.5 },
  { 'one_third', 1 / 3 },
  { 'pi', math.pi },
  { 'point1_plus_point2', 0.1 + 0.2 },
  { 'sig14', 1.2345678901234 },
  { 'sig15', 1.23456789012345 },
  { 'sig16', 1.234567890123456 },
  { 'sig16_round', 1.2345678901234567 },
  { 'small_1e_4', 1e-4 },
  { 'small_1e_5', 1e-5 },
  { 'neg_small_1e_5', -1e-5 },
  { 'big_1e15', 1e15 },
  { 'big_1e16', 1e16 },
  { 'big_1e17', 1e17 },
  { 'huge_1e300', 1e300 },
  { 'tiny_1e_300', 1e-300 },
  { 'huge_1e308', 1e308 },
  { 'int_3053700806959403', 3053700806959403 },
  { 'pow2_53_minus_1', 9007199254740991 },
  { 'pow2_53', 9007199254740992 },
  { 'pow2_53_plus_2', 9007199254740994 },
  { 'neg_pow2_53_plus_1', -9007199254740991 },
  { 'neg_pow2_53', -9007199254740992 },
  { 'pow2_31_minus_1', 2147483647 },
  { 'neg_pow2_31', -2147483648 },
}
for _, c in ipairs(float_cases) do
  run_encode('num_' .. c[1], c[2], '__NO_OPT__')
end

-- Decode numbers (integers, floats, -0.0, 2^53 +/- 1, large int > ptrdiff, invalid numbers)
local dec_num_cases = {
  { 'zero', '0' },
  { 'neg_zero_int', '-0' },
  { 'neg_zero_f', '-0.0' },
  { 'neg_zero_e0', '-0.0e0' },
  { 'neg_zero_eplus', '-0.0e+0' },
  { 'neg_zero_eminus', '-0.0e-0' },
  { 'neg_0e_0', '-0e-0' },
  { 'neg_0e_2', '-0e-2' },
  { 'neg_0eplus2', '-0e+2' },
  { 'pos_0_0', '0.0' },
  { 'int_100000_0', '100000.0' },
  { 'int_ws', '  -100000  ' },
  { 'exp_pos', '100000.5e+50' },
  { 'exp_neg', '-100000.5e-50' },
  { 'frac_zeros', '0.00500e+002' },
  { 'pow2_53_m1', '9007199254740991' },
  { 'pow2_53', '9007199254740992' },
  { 'pow2_53_p1', '9007199254740993' },
  { 'pow2_64', '18446744073709551616' },
  { 'huge_1e300', '1e300' },
  { 'nan_dec', 'NaN' },
  { 'inf_dec', 'Infinity' },
  { 'neg_inf_dec', '-Infinity' },
  { 'plus_one', '+1' },
  { 'leading_zero', '01' },
  { 'hex_num', '0x10' },
}
for _, c in ipairs(dec_num_cases) do
  run_decode('num_' .. c[1], c[2], '__NO_OPT__')
end

-- 3. NaN / Inf encode errors
run_encode('nan', 0 / 0, '__NO_OPT__')
run_encode('pos_inf', math.huge, '__NO_OPT__')
run_encode('neg_inf', -math.huge, '__NO_OPT__')

-- 4. All escape characters, including / with and without escape_slash, and embedded \0
local all_ctrl = {}
for b = 0, 31 do
  all_ctrl[#all_ctrl + 1] = string.char(b)
end
all_ctrl[#all_ctrl + 1] = string.char(127)
local ctrl_str = table.concat(all_ctrl)
run_encode('all_ctrl', ctrl_str, '__NO_OPT__')
run_encode('quotes_backslash_slash', '"\\/', '__NO_OPT__')
run_encode('slash_default', 'Test/a/b', '__NO_OPT__')
run_encode('slash_false', 'Test/a/b', { escape_slash = false })
run_encode('slash_true', 'Test/a/b', { escape_slash = true })
run_encode('slash_after_true', 'Test/a/b', '__NO_OPT__')
run_encode('embedded_nul', 'a\0b\0c', '__NO_OPT__')

-- Decode escapes
run_decode('esc_basic', [["\\\/\"\t\b\n\r\f"]])
run_decode('esc_slash', [["\/a"]])
run_decode('esc_nul_u0000', [["a\u0000b"]])
run_decode('esc_bmp', [["\u0041\u00e9\u20ac\uffff"]])
run_decode('esc_utf16_be_nul', '\0"a"')
run_decode('esc_utf16_le_nul', '"\0a"')
run_decode('esc_invalid_char', [["\x"]])
run_decode('esc_invalid_u', [["\u123G"]])
run_decode('esc_short_u', [["\u12"]])
run_decode('esc_unterm', '"unterminated')

-- 5. Invalid UTF-8 bytes
local invalid_utf8 = string.char(0x80, 0xff, 0xc0, 0xaf, 0xe0, 0x80)
run_encode('invalid_utf8', invalid_utf8, '__NO_OPT__')
run_decode('invalid_utf8', '"' .. invalid_utf8 .. '"', '__NO_OPT__')
run_encode('valid_utf8', '«ફ한😀', '__NO_OPT__')
run_decode('valid_utf8', '"«ફ한😀"', '__NO_OPT__')

-- 6. Surrogate pairs (valid & invalid)
run_decode('surr_min', [["\uD800\uDC00"]])
run_decode('surr_emoji', [["\uD83D\uDE00"]])
run_decode('surr_max', [["\uDBFF\uDFFF"]])
run_decode('surr_lone_high', [["\uD800"]])
run_decode('surr_lone_low', [["\uDC00"]])
run_decode('surr_high_plus_ascii', [["\uD800\u0041"]])
run_decode('surr_high_plus_high', [["\uD800\uD800"]])
run_decode('surr_high_plus_text', [["\uD800abc"]])

-- 7. Empty object vs empty array vs vim.NIL
run_encode('empty_array', {}, '__NO_OPT__')
run_encode('empty_dict', vim.empty_dict(), '__NO_OPT__')
run_encode('nested_empty', { a = {}, b = vim.empty_dict(), c = { {}, vim.empty_dict() } }, { sort_keys = true })
run_encode('nil_val', nil, '__NO_OPT__')
run_encode('vim_nil', vim.NIL, '__NO_OPT__')
run_encode('empty_string_key', { [''] = 42 }, '__NO_OPT__')
run_decode('empty_arr_dec', '[]', '__NO_OPT__')
run_decode('empty_obj_dec', '{}', '__NO_OPT__')
run_decode('empty_key_dec', '{"":42}', '__NO_OPT__')

-- 8. luanil combinations
local luanil_json = '{"arr":[1,2,null],"bar":[3,7],"foo":{"a":"b"},"baz":null}'
run_decode('luanil_default', luanil_json, '__NO_OPT__')
run_decode('luanil_empty_opts', luanil_json, {})
run_decode('luanil_both_false', luanil_json, { luanil = { object = false, array = false } })
run_decode('luanil_obj_true', luanil_json, { luanil = { object = true } })
run_decode('luanil_arr_true', luanil_json, { luanil = { array = true } })
run_decode('luanil_both_true', luanil_json, { luanil = { object = true, array = true } })
run_decode('luanil_top_null_false', 'null', { luanil = { object = false } })
run_decode('luanil_top_null_true', 'null', { luanil = { object = true } })

-- 9. Sparse arrays & non-array numeric keys
run_encode('dense_arr', { 1, 2, 3 }, '__NO_OPT__')
run_encode('sparse_within_safe', { [1] = 1, [5] = 5 }, '__NO_OPT__')
run_encode('sparse_at_safe10', { [1] = 1, [10] = 10 }, '__NO_OPT__')
run_encode('sparse_excessive_11', { [1] = 1, [11] = 11 }, '__NO_OPT__')
run_encode('sparse_excessive_100', { [1] = 1, [100] = 100 }, '__NO_OPT__')
run_encode('sparse_ratio_ok', { [1] = 1, [2] = 2, [3] = 3, [4] = 4, [5] = 5, [6] = 6, [12] = 12 }, '__NO_OPT__')
run_encode('key_zero', { [0] = 'z' }, '__NO_OPT__')
run_encode('key_neg', { [-1] = 'n' }, '__NO_OPT__')
run_encode('key_float', { [1.5] = 'f' }, '__NO_OPT__')
run_encode('key_mixed_str_int', { [1] = 'a', b = 'c' }, { sort_keys = true })

-- 10. indent & sort_keys
run_encode('indent_2sp_arr', { { a = 'a' }, { b = 'b' } }, { indent = '  ' })
run_encode('indent_2sp_obj', { a = { b = 1 } }, { indent = '  ' })
run_encode('indent_empty_str', { { a = 'a' }, { b = 'b' } }, { indent = '' })
run_encode('indent_abc', { a = { b = 1 } }, { indent = 'abc' })
run_encode('indent_empty_arr', {}, { indent = '  ' })
run_encode('indent_empty_dict', vim.empty_dict(), { indent = '  ' })
run_encode('sort_mixed', { a = 0, b = 0, ab = 0, [1] = 0, ['$'] = 0, [4] = 0, ['%'] = 0 }, { sort_keys = true })
run_encode('sort_utf8', { ['é'] = 1, ['a'] = 2, ['ß'] = 3, ['中'] = 4 }, { sort_keys = true })
run_encode('sort_and_indent', { z = { [2] = 'b', [-1] = 'a', k = 1 }, a = {} }, { sort_keys = true, indent = '  ' })

-- 11. skip_comments
run_decode('comment_line', '{//comment\n}', { skip_comments = true })
run_decode('comment_crlf', '{//comment\r\n}', { skip_comments = true })
run_decode('comment_in_str', '"test // /* */ string"//comment', { skip_comments = true })
run_decode('comment_multiline', '{/* A multi-line\ncomment*/}', { skip_comments = true })
run_decode('comment_between', '{"a" /* c1 */ : /* c2 */ 1}', { skip_comments = true })
run_decode('comment_unclosed', '{}/*Unclosed', { skip_comments = true })
run_decode('comment_disabled', '{//comment\n}', { skip_comments = false })
run_decode('comment_bad_next', '{"a":1/*x*/0}', { skip_comments = true })

-- 12. 1000-deep nesting (encode & decode)
local function make_nested_arr(n)
  local t = {}
  local cur = t
  for _ = 2, n do
    local nxt = {}
    cur[1] = nxt
    cur = nxt
  end
  return t
end

run_encode('depth_1000_ok', make_nested_arr(1000), '__NO_OPT__')
run_encode('depth_1001_err', make_nested_arr(1001), '__NO_OPT__')
run_decode('depth_1000_ok', string.rep('[', 1000) .. string.rep(']', 1000), '__NO_OPT__')
run_decode('depth_1001_err', string.rep('[', 1001) .. string.rep(']', 1001), '__NO_OPT__')
run_decode('depth_obj_1000_ok', string.rep('{"a":', 1000) .. '1' .. string.rep('}', 1000), '__NO_OPT__')
run_decode('depth_obj_1001_err', string.rep('{"a":', 1001) .. '1' .. string.rep('}', 1001), '__NO_OPT__')

-- 13. Trailing garbage & decode error messages
local err_cases = {
  { 'empty', '' },
  { 'ws_only', '   \t\n\r ' },
  { 'trailing_word', '{} trailing' },
  { 'trailing_num', '123 456' },
  { 'unquoted_key', '{a:"b"}' },
  { 'trailing_comma_arr', '[1,2,]' },
  { 'trailing_comma_obj', '{"a":1,}' },
  { 'missing_val', '{"a":}' },
  { 'missing_colon', '{"a" 1}' },
  { 'unclosed_arr', '[1, 2' },
  { 'unclosed_obj', '{"a": 1' },
  { 'bad_literal_t', 'tru' },
  { 'bad_literal_f', 'fals' },
  { 'bad_literal_n', 'nul' },
  { 'bad_token', '@' },
}
for _, c in ipairs(err_cases) do
  run_decode('err_' .. c[1], c[2], '__NO_OPT__')
end

-- 14. Encode errors & argument validation
run_encode('err_func', function() end, '__NO_OPT__')
run_encode('err_bool_key', { [true] = 1 }, '__NO_OPT__')
run_encode('err_bad_escape_slash', 'a', { escape_slash = 1 })
run_encode('err_bad_sort_keys', {}, { sort_keys = 'yes' })
run_encode('err_bad_opts_type', {}, 'not_a_table')
run_decode('err_bad_opts_type', '{}', 'not_a_table')
run_decode('err_bad_luanil_type', '{}', { luanil = 'nope' })
local ok0, err0 = pcall(vim.json.encode)
emit('enc:err_0args', (ok0 and 'OK\t' or 'ERR\t') .. strip_loc(err0))
local ok3, err3 = pcall(vim.json.encode, 1, {}, 3)
emit('enc:err_3args', (ok3 and 'OK\t' or 'ERR\t') .. strip_loc(err3))
local dok0, derr0 = pcall(vim.json.decode)
emit('dec:err_0args', (dok0 and 'OK\t' or 'ERR\t') .. strip_loc(derr0))
local dok3, derr3 = pcall(vim.json.decode, '1', {}, 3)
emit('dec:err_3args', (dok3 and 'OK\t' or 'ERR\t') .. strip_loc(derr3))
