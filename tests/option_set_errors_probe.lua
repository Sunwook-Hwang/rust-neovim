-- `:set` diagnostics must match the C editor, including which error number an
-- unknown option name produces (E518 from `:set`, E355 from `:let &name`).
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local commands = {
  -- Unknown names in every prefix and operator form.
  'set nosuchopt', 'set nosuchopt=1', 'set nosuchopt+=1', 'set nonosuchopt', 'set invnosuchopt',
  'set nosuchopt!', 'set nosuchopt?', 'set nosuchopt&', 'set nosuchopt<', 'setlocal nosuchopt',
  'setglobal nosuchopt=x', 'set ts=4 nosuchopt sw=2', 'set <t_xy>=1', 'set 1bad', 'set =3',
  -- Terminal options are accepted and ignored.
  'set t_xy=1', 'set t_Co=256', 'set <t_xy>',
  -- Other `:set` errors that share the dispatcher.
  'set ts=abc', 'set ts=', 'set ts=-1', 'set ts=0', 'set ts=99999', 'set nots', 'set invts', 'set ts!',
  'set et=1', 'set et+=1', 'set noet=1', 'set fdm=bogus', 'set fdm=', 'set bs=9', 'set bs=bogus',
  'set winhl=Bad', 'set ve=nope', 'set enc=latin1', 'set isk=@,', 'set cpo+=~', 'set mouse=q',
  'set shortmess=!', 'set lcs=tab:x', 'set fcs=fold:xy', 'set cc=abc', 'set so=-5', 'set scrolljump=-200',
  'set term=xterm', 'set all&', 'set all=1', 'set ts^=2', 'set ts-=1', 'set ts+=1', 'set ts<', 'setlocal ar<',
  'set titlelen=-1', 'set wh=0', 'set cmdheight=0', 'set numberwidth=30', 'set tw=-1', 'set sw=-1', 'set regexpengine=5',
  -- Unknown names outside `:set` keep their own error numbers.
  'let &nosuchopt = 1', 'let &l:nosuchopt = 1', 'echo &nosuchopt', 'echo exists("&nosuchopt")',
}
for _, command in ipairs(commands) do
  record(command, function()
    local result = {pcall(vim.api.nvim_exec2, command, {output = true})}
    return {result, vim.o.ts, vim.o.sw, vim.o.et, vim.o.fdm, vim.o.bs}
  end)
  vim.cmd('set ts& sw& et& fdm& bs& ve& cpo& mouse& lcs& fcs& cc& so& sj& wh& ch& nuw& tw& re& titlelen& isk& shm&')
end
record('api', function()
  return {pcall(vim.api.nvim_set_option_value, 'nosuchopt', 1, {}), pcall(vim.api.nvim_get_option_value, 'nosuchopt', {}),
          pcall(vim.api.nvim_get_option_info2, 'nosuchopt', {}), pcall(vim.fn.getbufvar, '%', '&nosuchopt', 'default')}
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
