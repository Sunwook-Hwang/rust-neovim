-- Isolated regex-engine workload. Run inside an editor whose current buffer is
-- the generated 20K-line Unicode file; writes JSON {case = {ms = [...], result = ...}}
-- to $REGEX_BENCH_OUT.
local reps = tonumber(os.getenv('REGEX_BENCH_REPS') or '7')
local fn, api = vim.fn, vim.api

local function scan(pat)
  -- full-buffer scan without wrap: from line 1 col 0, no match expected
  return function()
    api.nvim_win_set_cursor(0, { 1, 0 })
    return fn.search(pat, 'nW')
  end
end

local function count(pat)
  return function()
    return fn.execute('silent %s/' .. pat .. '//gn')
  end
end

local lines = api.nvim_buf_get_lines(0, 0, -1, true)
local long = {}
for i = 1, 200 do
  long[i] = string.rep('한글🙂 café e\204\129 ', 400) .. 'tail_' .. i
end
local function strpos(pat)
  return function()
    local hits, last = 0, nil
    for _, l in ipairs(lines) do
      local m = fn.matchstrpos(l, pat)
      if m[2] >= 0 then
        hits = hits + 1
        last = m
      end
    end
    return { hits, last }
  end
end

local cases = {
  { 'scan_ascii_literal', scan([[zzz_nomatch_value]]) },
  { 'scan_unicode_literal', scan([[한글🙂 zz]]) },
  { 'scan_ic_literal', scan([[\cÉCOLE_NOMATCH]]) },
  { 'scan_word_boundary', scan([[\<value_\d\+\>\s\+=\s\+"x]]) },
  { 'scan_char_class', scan([=[\v[[:alpha:]]+_\d+\s*\=\s*"[^"]*zz]=]) },
  { 'scan_composing', scan('e\204\129 nomatch') },
  { 'scan_visual', scan([[\%Vzz_nomatch]]) },
  { 'scan_bt_literal', scan([[\%#=1zzz_nomatch_value]]) },
  { 'scan_bt_class', scan([[\%#=1\v\w+_\d+\s*\=\s*"[^"]*zz]]) },
  { 'scan_backref', scan([[\(\w\+\) \1 zz]]) },
  { 'scan_lookbehind', scan([[\(café \)\@<=zz]]) },
  { 'scan_equivalence', scan([=[[[=e=]]colz]=]) },
  { 'scan_ignore_combining', scan([[\Ze nomatch]]) },
  { 'scan_lazy_dot', scan([[value_.\{-}zz]]) },
  { 'scan_codepoint', scan([[\%u1F642zz]]) },
  -- ignorecase + wide caseless range: Neovim folds every range member per input char.
  { 'scan_ic_hangul_range', scan([[\c[가-힣]\{4}🙂]]), slow = true },
  { 'count_all_lines', count([[\vvalue_\d+]]) },
  { 'count_ic_unicode', count([[\cécole]]) },
  { 'count_composing', count('e\204\129') },
  { 'matchstrpos_unicode', strpos([[\v\d+ café]]) },
  { 'matchstrpos_long_line', function()
    local hits = 0
    for _, l in ipairs(long) do
      if fn.matchstrpos(l, [[\ctail_\d\+$]])[2] >= 0 then
        hits = hits + 1
      end
    end
    return hits
  end },
  { 'matchstrpos_ic_class', strpos([=[\c\<[[:upper:]]\+\>]=]) },
}

-- \%V needs a visual area covering the buffer.
vim.cmd('silent normal! ggVG\27')
api.nvim_win_set_cursor(0, { 1, 0 })

local out = {}
local function bench()
for _, case in ipairs(cases) do
  local name, run = case[1], case[2]
  local ms, result = {}, nil
  if not case.slow then
    run() -- warm up
  end
  for _ = 1, case.slow and 1 or reps do
    local t0 = vim.uv.hrtime()
    result = run()
    ms[#ms + 1] = (vim.uv.hrtime() - t0) / 1e6
  end
  out[name] = { ms = ms, result = result }
end
end
local ok, err = pcall(bench)
if not ok then
  io.stderr:write('regex_engine.lua: ' .. tostring(err) .. '\n')
  vim.cmd('cquit 1')
end
local f = assert(io.open(assert(os.getenv('REGEX_BENCH_OUT')), 'w'))
f:write(vim.json.encode(out))
f:close()
vim.cmd('qa!')
