-- Insert-path parity probe (change_insert_string / change_insert_character_bytes).
-- Prints one JSON object: per case, the resulting buffer bytes' length and hash,
-- the cursor and the undo round-trip.
local cases = {}
local function case(name, lines, cursor, keys, opts)
  vim.cmd('enew!')
  vim.bo.textwidth = 0
  for k, v in pairs(opts or {}) do
    vim.opt_local[k] = v
  end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.api.nvim_win_set_cursor(0, cursor)
  vim.cmd('normal! ' .. vim.api.nvim_replace_termcodes(keys, true, false, true))
  local text = table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), '\n')
  local row = {
    bytes = #text,
    sha256 = vim.fn.sha256(text),
    cursor = vim.api.nvim_win_get_cursor(0),
    line_len = vim.fn.col('$') - 1,
    has_nl = text:find('\0', 1, true) ~= nil or vim.fn.getline(1):find('\n', 1, true) ~= nil,
  }
  vim.cmd('silent! undo 0')
  row.undo_sha256 = vim.fn.sha256(table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), '\n'))
  cases[#cases + 1] = { name = name, result = row }
end

local long1k = string.rep('a', 1000)
local long10k = string.rep('日本語x', 2500)
local tabs = string.rep('ab\tcd\t', 200)
for _, base in ipairs({ { 'empty', '' }, { 'short', 'hello world' }, { '1k', long1k }, { '10k', long10k } }) do
  local label, line = base[1], base[2]
  local mid = math.floor(#line / 2)
  -- Keep the cursor on a character boundary for the multibyte line.
  if label == '10k' then mid = 5000 end
  case(label .. ':i-char', { line }, { 1, mid }, 'ix')
  case(label .. ':i-mb-char', { line }, { 1, mid }, 'ié')
  case(label .. ':i-emoji', { line }, { 1, mid }, 'i😀')
  case(label .. ':i-batch', { line }, { 1, mid }, 'i' .. string.rep('xyz', 80))
  case(label .. ':i-col0', { line }, { 1, 0 }, 'iQ')
  case(label .. ':A-end', { line }, { 1, 0 }, 'Aend')
  case(label .. ':i-nul', { line }, { 1, mid }, 'i<C-v><C-@>z')
  case(label .. ':R-char', { line }, { 1, mid }, 'Rxy')
  case(label .. ':R-past-end', { line }, { 1, 0 }, '$Rxyz')
  case(label .. ':gR', { line }, { 1, mid }, 'gRxy')
  case(label .. ':multi-line', { line, line }, { 2, mid }, 'ix<Esc>kix')
end
case('tabs:gR-tab', { tabs }, { 1, 3 }, 'gRxyz\tq')
case('tabs:R-tab', { tabs }, { 1, 3 }, 'Rxyz')
case('tw:format', { long1k:sub(1, 70) .. ' tail' }, { 1, 70 }, 'a more words here', { textwidth = 40 })
case('tw:format-space', { 'aaaa bbbb cccc dddd eeee ffff gggg hhhh' }, { 1, 9 }, 'i iiii jjjj kkkk', { textwidth = 20 })
case('showmatch', { long1k }, { 1, 10 }, 'i(x)', { showmatch = true })
io.stdout:write(vim.json.encode(cases))
