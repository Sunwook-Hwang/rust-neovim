-- nvim_parse_cmd() seen from Vimscript: the printed dictionary and the order of
-- keys() and items() depend on key insertion order and must match the C editor.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local commands = {
  'echo', 'echo 1', 'edit!!', 's/a/b/ | echo', '%s/a/b/g', '1,2,3p', ';p', '1;2p', 'quit x',
  'verbose silent! 2,3p#', 'tab split', '0tab e', 'aboveleft vertical 3new x', 'windo echo 1',
  '$tabnew', '-1,+1d a 3', 'e ++enc=x +5 f', 'w !cat', 'r !ls', 'norm! dd', 'g/a/d',
  'filter /a/ ls', 'filter! a ls', 'filter',
  'hide confirm noautocmd keepmarks keepjumps lockmarks keepalt keeppatterns unsilent sandbox browse e x',
  '99verbose e', 'horizontal botright sp', 'topleft belowright leftabove rightbelow sp',
  'noswapfile e', 'silent! unsilent echo', 'legacy let x = 1',
}
for _, command in ipairs(commands) do
  record(command, function()
    vim.g.probe_command = command
    local out = {}
    for _, expression in ipairs({
      'string(nvim_parse_cmd(g:probe_command, {}))',
      'keys(nvim_parse_cmd(g:probe_command, {}))',
      'keys(nvim_parse_cmd(g:probe_command, {}).mods)',
      'items(nvim_parse_cmd(g:probe_command, {}).mods)',
      'keys(nvim_parse_cmd(g:probe_command, {}).mods.filter)',
      'keys(nvim_parse_cmd(g:probe_command, {}).magic)',
    }) do
      out[#out + 1] = {pcall(vim.fn.eval, expression)}
    end
    return out
  end)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
