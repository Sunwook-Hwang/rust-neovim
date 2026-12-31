-- Golden corpus for vendored C xdiff -> crates/xdiff (Rust) parity verification.
-- Line format: `<case_id>\t<hex_or_tuple_summary>` (UTF-8, LF terminated).
-- Captured once from the C-backed .21 binary; never regenerated from Rust.

local diff = vim.text and vim.text.diff or vim.diff

local function to_hex(s)
  return (s:gsub('.', function(c)
    return string.format('%02x', string.byte(c))
  end))
end

local function fmt_indices(hunks)
  local parts = {}
  for i, h in ipairs(hunks) do
    parts[i] = string.format('%d,%d,%d,%d', h[1], h[2], h[3], h[4])
  end
  return table.concat(parts, ';')
end

local function emit(tag, val)
  io.write(tag .. '\t' .. val .. '\n')
end

-- Deterministic LCG for large synthetic inputs
local function make_large_pair()
  local seed = 0x1234567
  local function next_u32()
    seed = (seed * 1103515245 + 12345) % 0x80000000
    return seed
  end
  local vocab = {
    'alpha', 'beta', 'gamma', 'delta', 'epsilon',
    '  if (x > 0) {', '  }', '', '\treturn 0;', '한글_line',
  }
  local a, b = {}, {}
  for i = 1, 2000 do
    local base = vocab[(next_u32() % #vocab) + 1]
    local line = (next_u32() % 4 == 0) and base or (base .. '_' .. tostring(i))
    a[#a + 1] = line
    local r = next_u32() % 20
    if r == 0 then
      -- delete line in b
    elseif r == 1 then
      b[#b + 1] = line
      b[#b + 1] = 'inserted_' .. tostring(i)
    elseif r == 2 then
      b[#b + 1] = 'modified_' .. line
    else
      b[#b + 1] = line
    end
  end
  return table.concat(a, '\n') .. '\n', table.concat(b, '\n') .. '\n'
end

local large_a, large_b = make_large_pair()

local cases = {
  { 'empty_both', '', '' },
  { 'empty_a', '', 'one\ntwo\n' },
  { 'empty_b', 'one\ntwo\n', '' },
  { 'identical', 'a\nb\nc\n', 'a\nb\nc\n' },
  { 'single_line_no_nl', 'hello', 'world' },
  { 'no_eof_nl_a', 'a\nb\nc', 'a\nb\nc\n' },
  { 'no_eof_nl_b', 'a\nb\nc\n', 'a\nb\nc' },
  { 'no_eof_nl_both_diff', 'a\nb\nc', 'a\nx\nc' },
  {
    'repeated_lines',
    'a\nb\na\nb\na\nb\nc\na\nb\na\nb\n',
    'a\nb\nc\na\nb\nx\na\nb\na\nb\nc\n',
  },
  {
    -- Classic patience/histogram vs myers divergence (boilerplate braces)
    'patience_vs_myers',
    table.concat({
      'void f1() {', '  int a = 1;', '  return;', '}', '',
      'void f2() {', '  int b = 2;', '  return;', '}', '',
    }, '\n'),
    table.concat({
      'void f1() {', '  int a = 1;', '  return;', '}', '',
      'void f_new() {', '  int x = 9;', '  return;', '}', '',
      'void f2() {', '  int b = 2;', '  return;', '}', '',
    }, '\n'),
  },
  {
    -- Classic indent-heuristic slide case
    'indent_slide',
    table.concat({
      'def foo():',
      '    a = 1',
      '    b = 2',
      '',
      '    return a + b',
      '',
      'def bar():',
      '    return 0',
      '',
    }, '\n'),
    table.concat({
      'def foo():',
      '    a = 1',
      '    b = 2',
      '',
      '    c = 3',
      '    d = 4',
      '',
      '    return a + b',
      '',
      'def bar():',
      '    return 0',
      '',
    }, '\n'),
  },
  {
    'crlf_vs_lf',
    'line1\r\nline2\r\nline3\r\nline4\r\n',
    'line1\nline2  \nline3\r\nchanged\n',
  },
  {
    'whitespace_tabs_blanks',
    'a b\tc\n\n  foo  \n\tbar\t\n   \nbaz\n',
    'a  b c\n  foo\n\nbar\n\nbaz \n',
  },
  {
    'unicode_utf8',
    '가나다\n😀😁😂\ne\xcc\x81\n끝\n',
    '가나다\n😀🚀😂\n\xc3\xa9\n끝\n추가\n',
  },
  { 'large_2k', large_a, large_b },
}

local algorithms = { 'myers', 'minimal', 'patience', 'histogram' }
local ws_sets = {
  { name = 'none', opts = {} },
  { name = 'iwhiteall', opts = { ignore_whitespace = true } },
  { name = 'iwhite', opts = { ignore_whitespace_change = true } },
  { name = 'iwhiteeol', opts = { ignore_whitespace_change_at_eol = true } },
  { name = 'iblank', opts = { ignore_blank_lines = true } },
  { name = 'icr', opts = { ignore_cr_at_eol = true } },
  { name = 'iwhite_iblank', opts = { ignore_whitespace_change = true, ignore_blank_lines = true } },
  { name = 'iwhiteeol_icr', opts = { ignore_whitespace_change_at_eol = true, ignore_cr_at_eol = true } },
}

-- 1. Full flag matrix on indices for all cases
for _, c in ipairs(cases) do
  local cid, a, b = c[1], c[2], c[3]
  for _, alg in ipairs(algorithms) do
    for _, ih in ipairs({ false, true }) do
      for _, ws in ipairs(ws_sets) do
        -- Keep large_2k focused on key ws modes to keep golden compact & fast
        if cid == 'large_2k' and ws.name ~= 'none' and ws.name ~= 'iwhite' and ws.name ~= 'iblank' then
          goto continue
        end
        local opts = {
          result_type = 'indices',
          algorithm = alg,
          indent_heuristic = ih,
        }
        for k, v in pairs(ws.opts) do
          opts[k] = v
        end
        local hunks = diff(a, b, opts)
        emit(
          string.format('idx:%s:%s:ih=%d:%s', cid, alg, ih and 1 or 0, ws.name),
          fmt_indices(hunks)
        )
        ::continue::
      end
    end
  end
end

-- 2. Unified output byte-exact checks with ctxlen & interhunkctxlen variations
local unified_cases = { 'empty_a', 'no_eof_nl_a', 'no_eof_nl_b', 'no_eof_nl_both_diff', 'indent_slide', 'crlf_vs_lf', 'whitespace_tabs_blanks', 'unicode_utf8' }
local case_map = {}
for _, c in ipairs(cases) do
  case_map[c[1]] = c
end

for _, cid in ipairs(unified_cases) do
  local c = case_map[cid]
  for _, ctx in ipairs({ 0, 1, 3, 10 }) do
    for _, inter in ipairs({ 0, 1, 5 }) do
      local out = diff(c[2], c[3], {
        result_type = 'unified',
        algorithm = 'histogram',
        indent_heuristic = true,
        ctxlen = ctx,
        interhunkctxlen = inter,
      })
      emit(string.format('uni:%s:ctx=%d:ihc=%d', cid, ctx, inter), to_hex(out))
    end
  end
end

-- 3. on_hunk callback (full + early abort on return -1)
do
  local c = case_map['repeated_lines']
  local seen_all = {}
  diff(c[2], c[3], {
    algorithm = 'myers',
    on_hunk = function(sa, ca, sb, cb)
      seen_all[#seen_all + 1] = { sa, ca, sb, cb }
    end,
  })
  emit('on_hunk:all', fmt_indices(seen_all))

  local seen_stop = {}
  local ok_stop, err_stop = pcall(diff, c[2], c[3], {
    algorithm = 'myers',
    on_hunk = function(sa, ca, sb, cb)
      seen_stop[#seen_stop + 1] = { sa, ca, sb, cb }
      return -1
    end,
  })
  emit('on_hunk:abort_first', tostring(ok_stop) .. '|' .. tostring(err_stop) .. '|' .. fmt_indices(seen_stop))
end

-- 4. linematch integration
for _, cid in ipairs({ 'patience_vs_myers', 'indent_slide', 'whitespace_tabs_blanks', 'unicode_utf8' }) do
  local c = case_map[cid]
  for _, lm in ipairs({ true, 60 }) do
    for _, iw in ipairs({ false, true }) do
      local hunks = diff(c[2], c[3], {
        result_type = 'indices',
        algorithm = 'histogram',
        linematch = lm,
        ignore_whitespace = iw,
      })
      emit(
        string.format('lm:%s:lm=%s:iw=%d', cid, tostring(lm), iw and 1 or 0),
        fmt_indices(hunks)
      )
    end
  end
end
