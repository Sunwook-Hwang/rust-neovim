-- A typed command line stays "typed" after a new buffer or 'keymap' reset runs
-- keymap_init(): ":s" then reports "4 substitutions on 1 line", which it only
-- does on one line when the command was typed.  Must match the C editor.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local commands = {
  's/a/b/g',
  'split | s/a/b/g',
  'set keymap= | s/a/b/g',
  'setlocal keymap= | s/a/b/g',
  'new | wincmd p | s/a/b/g',
  'vnew | wincmd p | s/a/b/g',
  'tabnew | tabprevious | s/a/b/g',
  'enew! | call setline(1, "aaaa") | s/a/b/g',
  'copen | wincmd p | s/a/b/g',
  'new | set keymap= | wincmd p | s/a/b/g',
  'set keymap= | new | call setline(1, "aaaa") | s/a/b/g',
}
for _, typed in ipairs({true, false}) do
  for _, command in ipairs(commands) do
    record((typed and 'typed: ' or 'not typed: ') .. command, function()
      vim.cmd('silent! only! | silent! tabonly! | silent! %bwipe! | messages clear')
      vim.fn.setline(1, 'aaaa')
      vim.v.statusmsg = ''
      vim.v.errmsg = ''
      vim.api.nvim_feedkeys(vim.keycode(':' .. command .. '<CR>'), typed and 'tx' or 'nx', false)
      return {vim.fn.execute('messages'), vim.v.statusmsg, vim.v.errmsg, vim.fn.getline(1), vim.fn.winnr('$'), vim.fn.tabpagenr('$')}
    end)
  end
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
