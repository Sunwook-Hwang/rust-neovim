-- Insert-mode completion shows "match N of M" when the number of matches is
-- known and "match N" when it is not (the scan was interrupted before it
-- counted them).  complete_check() with typed keys still pending marks the
-- completion as interrupted, which is how the cases below reach "match N".
-- Neither form may report an error.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local function keys(s) vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes(s, true, false, true), 'tx', false) end
local cases = {
  {'next match from another window', 'cc<C-n><Esc>'},
  {'previous match from another window', 'cc<C-p><Esc>'},
  {'two steps forward', 'cc<C-n><C-n><Esc>'},
  {'forward then back', 'cc<C-n><C-p><Esc>'},
  {'accept and complete again', 'cc<C-n><C-y><C-p><Esc>'},
  {'keyword with a typed prefix', 'ccot<C-n><Esc>'},
  {'keyword completion via CTRL-X', 'ccot<C-x><C-n><Esc>'},
  {'whole line completion', 'ccot<C-x><C-l><Esc>'},
  {'matches in the same buffer', 'ccfoo<Esc>ofo<C-n><C-n><Esc>'},
}
for _, interrupted in ipairs({false, true}) do
  for index, case in ipairs(cases) do
    record((interrupted and 'after complete_check ' or 'plain ') .. index .. ': ' .. case[1], function()
      vim.cmd('silent! only! | silent! %bwipe! | set all& | imapclear | messages clear')
      vim.cmd([[inoremap <F7> <C-r>=complete_check()<CR>]])
      if interrupted then keys('A<F7><Esc>') end
      vim.cmd('enew!')
      vim.cmd([[new | call setline(1, ['other otter otto', 'foozle foot fool']) | wincmd p]])
      vim.v.errmsg = ''
      keys(case[2])
      return {vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getpos('.'), vim.v.errmsg, vim.fn.execute('messages')}
    end)
  end
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
