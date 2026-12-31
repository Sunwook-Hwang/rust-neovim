-- Compare public option and command-line behavior, including callbacks and editing.
local report = {}
local function record(name, callback)
  local ok, value = pcall(callback)
  report[#report + 1] = {name, ok, ok and value or tostring(value)}
end
vim.o.swapfile = false
vim.o.more = false
local option_cases = {
  {'number', true}, {'number', false}, {'relativenumber', true},
  {'tabstop', 4}, {'tabstop', 0}, {'shiftwidth', 0}, {'shiftwidth', 8},
  {'softtabstop', -1}, {'scrolloff', 3}, {'sidescrolloff', 4},
  {'winheight', 0}, {'winwidth', 0}, {'numberwidth', 1}, {'numberwidth', 21},
  {'signcolumn', 'auto:1-3'}, {'signcolumn', 'yes:2'}, {'signcolumn', 'invalid'},
  {'listchars', 'tab:>-,trail:·,multispace:·+'}, {'listchars', 'tab:🙂-'},
  {'fillchars', 'eob:~,fold:-'}, {'fillchars', 'eob:🙂'},
  {'ambiwidth', 'double'}, {'ambiwidth', 'single'}, {'ambiwidth', 'invalid'},
  {'display', 'lastline,uhex'}, {'display', 'invalid'},
  {'iskeyword', '@,48-57,_,192-255'}, {'iskeyword', '@,48-57,_,-'},
  {'completeopt', 'menu,menuone,noselect'}, {'completeopt', 'invalid'},
  {'wildoptions', 'pum,tagfile'}, {'wildoptions', 'invalid'},
  {'wildmode', 'longest:full,full'}, {'wildmode', 'invalid'},
  {'fileformat', 'dos'}, {'fileformat', 'unix'}, {'fileformat', 'invalid'},
  {'fileencoding', 'utf-8'}, {'filetype', 'lua'}, {'filetype', 'bad/name'},
  {'comments', 's1:/*,mb:*,ex:*/,://'}, {'comments', 'invalid'},
  {'foldmethod', 'manual'}, {'foldmethod', 'invalid'},
  {'matchpairs', '(:),{:},[:]'}, {'matchpairs', 'invalid'},
  {'mousescroll', 'ver:2,hor:4'}, {'mousescroll', 'ver:-1'},
  {'statusline', '%f %=%l:%c'}, {'statusline', '%{'},
  {'eventignore', 'BufEnter,WinEnter'}, {'eventignore', 'invalid'},
  {'eventignore', ''}, {'spelllang', 'en'}, {'spelllang', 'bad/name'},
}
for index, case in ipairs(option_cases) do
  record('option-' .. index, function()
    local old = vim.api.nvim_get_option_value(case[1], {})
    local ok, err = pcall(vim.api.nvim_set_option_value, case[1], case[2], {})
    local value = vim.api.nvim_get_option_value(case[1], {})
    vim.api.nvim_set_option_value(case[1], old, {})
    return {ok, ok and '' or tostring(err), value}
  end)
end
for _, command in ipairs({'setlocal tabstop=5', 'setglobal tabstop=7',
  'set tabstop&', 'set listchars+=space:.', 'set listchars-=space:.',
  'set completeopt+=preview', 'set completeopt-=preview', 'set completeopt^=menu',
  'set shortmess+=I', 'set shortmess-=I', 'set whichwrap+=h,l', 'set whichwrap-=h,l'}) do
  record(command, function()
    vim.cmd(command)
    return {vim.o.tabstop, vim.bo.tabstop, vim.o.listchars, vim.o.completeopt,
      vim.o.shortmess, vim.o.whichwrap}
  end)
end
local completions = {
  {'set tab', 'cmdline'}, {'set no', 'cmdline'}, {'set inv', 'cmdline'},
  {'set listchars=', 'cmdline'}, {'set completeopt=', 'cmdline'},
  {'set signcolumn=', 'cmdline'}, {'set wildmode=', 'cmdline'},
  {'lua vim.api.nvim_get_', 'cmdline'}, {'highlight Nor', 'cmdline'},
  {'help opt', 'cmdline'}, {'au Buf', 'cmdline'}, {'map <C-', 'cmdline'},
  {'set', 'command'}, {'tab', 'option'}, {'manual', 'filetype'},
  {'Buf', 'event'}, {'N', 'highlight'}, {'utf', 'encoding'},
  {'fold', 'function'}, {'buffer', 'expression'},
}
for index, case in ipairs(completions) do
  record('completion-' .. index, function() return vim.fn.getcompletion(case[1], case[2]) end)
end
local function keys(value)
  return vim.api.nvim_replace_termcodes(value, true, false, true)
end
vim.api.nvim_buf_set_lines(0, 0, -1, false, {'alpha 한글🙂', 'beta alpha', 'gamma'})
local events = {}
vim.api.nvim_create_autocmd({'CmdlineEnter', 'CmdlineLeave'}, {
  callback = function(args)
    events[#events + 1] = {args.event, vim.fn.getcmdtype(), vim.fn.getcmdline(),
      vim.v.event.abort or false}
  end,
})
for index, input in ipairs({
  ':let g:probe="abcdef"<Left><Left><BS>X<CR>',
  ':let g:probe="한글🙂"<Home><End><Left><BS>x<CR>',
  ':let g:probe="cancel"<Esc>',
  ':let g:probe="control"<C-U>let g:probe="reset"<CR>',
  ':let g:probe="word delete"<C-W>"replacement"<CR>',
  '/alpha<CR>', '?beta<CR>', ':<Up><Esc>',
}) do
  record('editing-' .. index, function()
    vim.api.nvim_feedkeys(keys(input), 'xt', false)
    return {vim.g.probe or '', vim.fn.getpos('.'), vim.fn.histget(':', -1),
      vim.fn.histget('/', -1), vim.fn.getcmdtype(), vim.fn.getcmdpos()}
  end)
end
record('events', function() return events end)
record('command-window-cancel', function()
  local before = vim.api.nvim_get_current_win()
  vim.api.nvim_feedkeys(keys('q:<C-C><Esc>'), 'xt', false)
  return {vim.api.nvim_get_current_win() == before, #vim.api.nvim_list_wins(),
    vim.fn.getcmdwintype(), vim.fn.mode()}
end)
local file = assert(io.open(assert(os.getenv('REOVIM_REPORT')), 'w'))
file:write(vim.json.encode(report)); file:close()
vim.cmd('qa!')
