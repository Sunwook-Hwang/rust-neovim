-- Probe for tests/nfa_statelist_reuse_verify.py: NFA regex results across consecutive and nested
-- nfa_regmatch calls (lookaround/\@> recursion, syntax \z(), :s, search) and patterns of very
-- different sizes, so reused state-list buffers of every capacity are exercised.
local out = {}
local function rec(name, value)
  out[#out + 1] = name .. '\t' .. vim.inspect(value, { newline = ' ', indent = '' })
end

local lines = {}
for i = 1, 60 do
  lines[i] = ('foo%d bar_%d = baz(%d) -- end%s'):format(i, i * 7, i % 5, i % 3 == 0 and ' foobar' or '')
end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)

local patterns = {
  [[\v(foo|bar)\d+]],
  [[\(foo\)\@<=\d\+]],
  [[\(bar_\)\@<!\d\+]],
  [[\vbaz\(\d\)@=]],
  [[\v(\d+)@>\s]],
  [[foo\%(\d\+\)\@=\d]],
  [[\v^(\w+)\s+(\w+)\s+\=\s+(\w+)\((\d)\)]],
  [[\c\<FOO\d*\>]],
  [[\%(end\)\@<=\s*foobar$]],
  [[\v(a|b|c|d|e|f|g|h|i|j|k|l|m|n|o|p|q|r)+_\d{1,3}]],
}
-- A pattern well above the kept-buffer cap (hundreds of NFA states).
local alts = {}
for i = 1, 120 do
  alts[i] = ('word%dx'):format(i)
end
patterns[#patterns + 1] = [[\v<(]] .. table.concat(alts, '|') .. [[|foo4\d)>]]

for engine = 0, 2, 2 do
  vim.o.regexpengine = engine
  for pi, pat in ipairs(patterns) do
    local hits = {}
    for li, line in ipairs(lines) do
      local m = vim.fn.matchlist(line, pat)
      if #m > 0 and #hits < 8 then
        hits[#hits + 1] = { li, m[1], m[2], m[3] }
      end
    end
    rec(('match.e%d.p%d'):format(engine, pi), hits)
    rec(('count.e%d.p%d'):format(engine, pi), vim.fn.searchcount({ pattern = pat, maxcount = 0 }).total)
  end
  -- Alternate a small and the large pattern so reused buffers change size between calls.
  local seq = {}
  for i = 1, 20 do
    seq[i] = vim.fn.match(lines[i], i % 2 == 0 and patterns[#patterns] or patterns[2])
  end
  rec(('alternate.e%d'):format(engine), seq)
end
vim.o.regexpengine = 0

-- Syntax with lookbehind, \z() and nested regions; synID per column calls the NFA per item.
vim.cmd([[
syntax clear
syntax match T2Num /\(_\)\@<=\d\+/
syntax match T2Call /\<baz\ze(/
syntax region T2Comment start=/--/ end=/$/ contains=T2Tag
syntax match T2Tag /\<foobar\>/ contained
syntax region T2Z start=/baz(\z(\d\))/ end=/\z1)/ keepend oneline
]])
local syn = {}
for li = 1, 12 do
  local row = {}
  for col = 1, #lines[li], 3 do
    row[#row + 1] = vim.fn.synIDattr(vim.fn.synID(li, col, 1), 'name')
  end
  syn[li] = table.concat(row, ',')
end
rec('syntax', syn)

-- :substitute with lookaround and backrefs.
vim.cmd([[silent! %s/\v(foo)@<=(\d+)/<\2>/g]])
vim.cmd([[silent! %s/\(baz(\)\@<=\(\d\))/\2!)/]])
rec('substitute', vim.api.nvim_buf_get_lines(0, 0, 8, false))

-- searchpos over the whole buffer with a nested assertion.
vim.api.nvim_win_set_cursor(0, { 1, 0 })
local pos = {}
for _ = 1, 10 do
  pos[#pos + 1] = vim.fn.searchpos([=[\v(\d+)@>\s*[=]]=], 'W')
end
rec('searchpos', pos)

local report = assert(io.open(assert(os.getenv('T2_REPORT')), 'w'))
report:write(table.concat(out, '\n') .. '\n')
report:close()
