-- 'cmdheight' is raised by shrinking the window frames above the command line.
-- When they cannot give up enough lines the editor reports E36 once and keeps
-- the height it had; that fallback must not run the option callbacks again.
-- ":set all&" resets 'showtabline', 'laststatus', 'cmdheight' and 'winbar'
-- without laying the windows out again, which is how the frames end up with
-- less room than the option values suggest.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local function state()
  return {vim.o.lines, vim.o.cmdheight, vim.o.showtabline, vim.o.laststatus, vim.fn.winnr('$'), vim.fn.winheight(0),
          vim.fn.getwininfo()[1].winrow, vim.fn.getwininfo()[1].winbar, vim.v.errmsg}
end
local cases = {
  {'set lines=5', 'set showtabline=2', 'set all&', 'set cmdheight=4'},
  {'set lines=5', 'set showtabline=2', 'set all&', 'set cmdheight=2'},
  {'set lines=5', 'set showtabline=2', 'set all&', 'set cmdheight=4', 'set cmdheight=1', 'set cmdheight=3'},
  {'set lines=6', 'set showtabline=2', 'set all&', 'set cmdheight=5'},
  {'set lines=5', 'set showtabline=2', 'set all&', 'set cmdheight=0', 'set all&', 'set winbar=x', 'resize -2'},
  {'set lines=5', 'set showtabline=2', 'set all&', 'set cmdheight=0', 'set all&', 'set winbar=x', 'resize +2'},
  {'set lines=5', 'set winbar=x', 'set all&', 'set cmdheight=4'},
  {'set lines=5', 'set laststatus=0', 'set all&', 'set cmdheight=4'},
  {'set lines=5', 'set showtabline=2', 'set all&', 'split', 'set cmdheight=4'},
  {'set lines=5', 'set showtabline=2', 'set all&', 'wincmd _'},
  {'set lines=5', 'set showtabline=2', 'set all&', 'set cmdheight=4', 'set showtabline=2', 'set cmdheight=1'},
  {'set lines=8', 'set showtabline=2', 'set all&', 'split', 'setlocal winfixheight', 'set cmdheight=7'},
  {'set lines=5', 'set cmdheight=4'},
  {'set lines=5', 'set cmdheight=9'},
  {'set lines=5', 'set showtabline=2', 'set cmdheight=4'},
}
for index, case in ipairs(cases) do
  record(index .. ': ' .. table.concat(case, ' | '), function()
    -- Bring the layout back in step with the options before each case.
    vim.cmd('silent! only!')
    vim.cmd('set all&')
    for _, command in ipairs({'set lines=24', 'set showtabline=2', 'set showtabline=1', 'set cmdheight=2', 'set cmdheight=1'}) do
      pcall(vim.cmd, command)
    end
    local steps = {state()}
    for _, command in ipairs(case) do
      vim.v.errmsg = ''
      local result = {pcall(vim.api.nvim_exec2, command, {output = true})}
      steps[#steps + 1] = {command, result, state()}
    end
    return steps
  end)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
