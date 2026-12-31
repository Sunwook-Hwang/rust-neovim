-- Collection-range x case-folding matrix. Writes one JSON array of
-- [key, result] pairs to $REGEX_ICASE_OUT; tests/regex_icase_range_compare.py
-- runs it under the reference Neovim and Rvi and requires identical output.
local fn = vim.fn

local function u(cp)
  return fn.nr2char(cp)
end

-- Characters whose fold leaves their block or folds many-to-one, plus plain
-- members and neighbours of every range below.
local specials = {
  0x212A, 0x17F, 0x1E9E, 0xDF, 0x130, 0x131, 0x2126, 0x212B, 0x3A9, 0x3C9,
  0xC5, 0xE5, 0x6B, 0x4B, 0x73, 0x53, 0x69, 0x49, 0x178, 0xFF, 0x1C4, 0x1C5,
  0x1C6, 0x3C2, 0x3C3, 0x3A3, 0x390, 0x1FD3, 0x401, 0x451, 0x410, 0x44F,
  0x1E00, 0x1E01, 0x1EFF, 0x2C00, 0x2C30, 0xFF21, 0xFF41, 0x10400, 0x10428,
  0xAC00, 0xAC01, 0xD7A3, 0xD7A4, 0x1100, 0x3131, 0x1F642, 0x41, 0x5A, 0x61,
  0x7A, 0x40, 0x5B, 0x60, 0x7B, 0x30, 0x20, 0xC0, 0xFE, 0x140, 0x141, 0x142,
  0x27E, 0x27F, 0x280, 0x2100, 0x2200, 0x391, 0x3C9, 0x4FF,
}

local lines = {}
for _, cp in ipairs(specials) do
  lines[#lines + 1] = u(cp)
end
local mixed = {}
for i, cp in ipairs(specials) do
  mixed[#mixed + 1] = u(cp)
  if i % 6 == 0 then
    lines[#lines + 1] = table.concat(mixed)
    mixed = {}
  end
end
lines[#lines + 1] = table.concat(mixed)
lines[#lines + 1] = '한글🙂 1 payload_text'
lines[#lines + 1] = 'KELVIN' .. u(0x212A) .. 'elvin ſtraße STRASSE ẞ İstanbul ıi Ωω Åå'
lines[#lines + 1] = 'Ἀθῆναι Москва ёЁ'
vim.api.nvim_buf_set_lines(0, 0, -1, true, lines)

local ranges = {
  -- (a) out-of-block folds against narrow ASCII ranges
  '[a-z]', '[A-Z]', '[k-k]', '[s-s]', '[K-K]', '[S-S]', '[i-i]', '[I-I]',
  '[^a-z]', '[^k-k]',
  -- (b) widths just below / at / above the full-scan limit (high - low = 255/256/257)
  '[\\u0041-\\u0140]', '[\\u0041-\\u0141]', '[\\u0041-\\u0142]',
  '[\\u017f-\\u027e]', '[\\u017f-\\u027f]', '[\\u0180-\\u0280]',
  '[\\u2027-\\u2126]', '[\\u2100-\\u2200]', '[\\u2100-\\u2201]',
  '[\\u1e00-\\u1eff]', '[\\u1e00-\\u1f00]', '[\\u1e9e-\\u1f9e]',
  '[\\u00c0-\\u01c0]', '[\\u00df-\\u01df]', '[\\u0130-\\u0230]',
  -- (c) caseless Hangul, Greek, Cyrillic, Latin-1, wide/astral ranges
  '[가-힣]', '[가-힣]\\{4}🙂', '[À-ÿ]', '[Α-ω]', '[А-я]', '[Ѐ-ӿ]',
  '[\\u0001-\\U0010ffff]', '[\\uff00-\\U000104ff]', '[ｚ-𐐀]',
  -- (d) negated collections
  '[^가-힣]', '[^Α-ω]', '[^\\u0041-\\u0142]', '[^\\u2100-\\u2201]',
}

local optsets = {
  { name = 'noic', ic = false, scs = false },
  { name = 'ic', ic = true, scs = false },
  { name = 'ic_scs', ic = true, scs = true },
}

local function try(f)
  local ok, res = pcall(f)
  if ok then
    return res
  end
  return { err = tostring(res):gsub('^.-(E%d+)', '%1') }
end

local out = {}
local function run()
for _, engine in ipairs({ 0, 1, 2 }) do
  vim.o.regexpengine = engine
  for _, o in ipairs(optsets) do
    vim.o.ignorecase = o.ic
    vim.o.smartcase = o.scs
    for _, r in ipairs(ranges) do
      for _, prefix in ipairs({ '', '\\c', '\\C' }) do
        local pat = prefix .. r
        local key = table.concat({ engine, o.name, pat }, ' ')
        out[#out + 1] = { key .. ' matchstrpos', try(function()
          local res = {}
          for i, l in ipairs(lines) do
            local m = fn.matchstrpos(l, pat)
            if m[2] >= 0 then
              res[#res + 1] = { i, m[1], m[2], m[3] }
            end
          end
          return res
        end) }
        out[#out + 1] = { key .. ' searchpos', try(function()
          local res = {}
          vim.api.nvim_win_set_cursor(0, { 1, 0 })
          local first = fn.searchpos(pat, 'cW')
          while first[1] > 0 and #res < 2000 do
            res[#res + 1] = first
            first = fn.searchpos(pat, 'W')
          end
          return res
        end) }
        out[#out + 1] = { key .. ' count', try(function()
          return fn.execute('silent! %s/' .. pat:gsub('/', '\\/') .. '//gn')
        end) }
      end
    end
  end
end
end
local ok, err = pcall(run)
if not ok then
  io.stderr:write('regex_icase_range.lua: ' .. tostring(err) .. '\n')
  vim.cmd('cquit 1')
end

local f = assert(io.open(assert(os.getenv('REGEX_ICASE_OUT')), 'w'))
f:write(vim.json.encode(out))
f:close()
vim.cmd('qa!')
