-- input({'highlight': Fn}) colours the prompt with the chunks Fn returns.
-- A chunk whose start, end or group cannot be converted (a List where a
-- Number or String is needed) already reports E745/E730/... through the
-- conversion itself; the editor then drops the colours and keeps prompting.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local cases = {
  {'start is a List', "[[[], 1, 'Error']]"},
  {'start is a Dict', "[[{}, 1, 'Error']]"},
  {'start is a Float', "[[0.0, 1, 'Error']]"},
  {'end is a List', "[[0, [], 'Error']]"},
  {'end is a Funcref', "[[0, function('tr'), 'Error']]"},
  {'group is a List', "[[0, 1, []]]"},
  {'group is a Dict', "[[0, 1, {}]]"},
  {'second chunk start is a List', "[[0, 1, 'Error'], [[], 2, 'Error']]"},
  {'valid chunk', "[[0, 1, 'Error']]"},
  {'group is a Number', "[[0, 1, 5]]"},
  {'start is a String', "[['0', 1, 'Error']]"},
  {'not a List', "0"},
  {'item is not a List', "[0]"},
  {'wrong item length', "[[0, 1]]"},
  {'start out of range', "[[7, 8, 'Error']]"},
  {'end out of range', "[[0, 8, 'Error']]"},
  {'callback throws', "execute('throw 1')"},
}
for index, case in ipairs(cases) do
  record(index .. ': ' .. case[1], function()
    vim.cmd('messages clear')
    vim.v.errmsg = ''
    vim.g.probe_result = nil
    vim.g.probe_calls = 0
    vim.cmd('function! ProbeHighlight(text)\n  let g:probe_calls += 1\n  return ' .. case[2] .. '\nendfunction')
    local keys = vim.api.nvim_replace_termcodes(
      [[:let g:probe_result = input({'prompt': '>', 'highlight': 'ProbeHighlight'})<CR>ab<CR>]], true, false, true)
    vim.api.nvim_feedkeys(keys, 'tx', false)
    return {vim.g.probe_result, vim.g.probe_calls, vim.v.errmsg, vim.fn.execute('messages')}
  end)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
