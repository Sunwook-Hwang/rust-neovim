-- A pattern delimiter byte above 0x7f: the C editor compares it as a signed
-- char, so :global, :sort, :catch, :syntax and :match find the closing
-- delimiter, while :substitute (which stores it as an unsigned byte) does not.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local delimiters = {'é', 'ÿ', '❤', '\128', '\233', '\255', '#'}
local templates = {
  'g DoneDd', 'v DoneDd', 'g! DoneDd', 'global DoneDs/t/T/', 'g DoneD', 'g Done',
  'sort DoneD', 'sort D[a-z]D r', 'sort! DtD', 'sort n DxD',
  'try | throw "one" | catch DoneD | echo "caught" | endtry', 'try | throw "one" | catch Done | echo "caught" | endtry',
  'syn match ProbeGroup DoneD', 'syn match ProbeGroup DoneD contained', 'syn match ProbeGroup DoneDms=s+1',
  'syn region ProbeRegion start=DoneD end=DtwoD', 'syn region ProbeRegion matchgroup=X start=DaD skip=DbD end=DcD',
  'syn sync match ProbeSync DoneD', 'syn sync linecont DoneD',
  'match Search DoneD', '2match Search DoneD',
  's \128one\128X\128', 's \128one\128X\128g',
}
for _, template in ipairs(templates) do
  for _, delimiter in ipairs(delimiters) do
    local command = template:gsub('D', function() return delimiter end)
    local label = command:gsub('[\128-\255]', function(c) return ('\\x%02x'):format(c:byte()) end)
    record(label, function()
      vim.cmd('syntax clear | call clearmatches()')
      vim.api.nvim_buf_set_lines(0, 0, -1, false, {'one two', 'three', 'four five six', 'one more'})
      vim.fn.setreg('/', 'two')
      vim.v.errmsg = ''
      local result = {pcall(vim.api.nvim_exec2, command, {output = true})}
      return {result, vim.v.errmsg, vim.fn.getreg('/'), vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.execute('syntax list'), vim.fn.getmatches()}
    end)
  end
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
