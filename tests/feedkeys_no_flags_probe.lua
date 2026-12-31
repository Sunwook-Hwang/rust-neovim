-- feedkeys({string}) without the {mode} argument queues the keys as if typed,
-- with mappings applied. The builtin passes "no flags" on as a NULL string,
-- which the receiving side has to treat as an empty flag string.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, (vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
local calls = {
  [[call feedkeys("ihello\<Esc>")]], [[call feedkeys("Q")]], [[call feedkeys("Q", "")]], [[call feedkeys("Q", "n")]], [[call feedkeys("Q", "m")]],
  [[call feedkeys("Q", "t")]], [[call feedkeys("")]], [[call feedkeys("", "")]], [[call feedkeys("dd")]], [[call feedkeys("x") | call feedkeys("x")]],
  [[call feedkeys("x") | call feedkeys("ia\<Esc>", "i")]], [[call feedkeys(":let g:probe_ran = 1\<CR>")]], [[call feedkeys("A é漢\<Esc>")]],
  [[call feedkeys(1)]], [[call feedkeys("x", 1)]], [[call feedkeys([])]], [[call feedkeys("x", [])]], [[call feedkeys()]], [[call feedkeys("x", "n", "z")]],
  [[call feedkeys("x", v:_null_string)]], [[call feedkeys(v:_null_string)]], [[sandbox call feedkeys("x")]], [[echo feedkeys("x")]],
  [[let g:probe_ran = execute('call feedkeys("x")')]], [[lua vim.fn.feedkeys("x")]], [[lua vim.fn.feedkeys("Q")]], [[lua vim.api.nvim_feedkeys("Q", "", true)]],
  [[call feedkeys("\<Plug>(probe)")]], [[call feedkeys("\<Plug>(probe)", "n")]], [[call call('feedkeys', ["Q"])]], [[call map(["x", "Q"], 'feedkeys(v:val)')]],
  [[call feedkeys("ix\<C-o>") | call feedkeys(":let g:probe_ran = mode(1)\<CR>\<Esc>")]], [[call feedkeys("x", "x")]], [[call feedkeys("x", "nx")]],
}
for _, call in ipairs(calls) do
  record(call, function()
    vim.cmd('silent! only! | silent! %bwipeout! | mapclear | silent! unlet g:probe_ran')
    vim.cmd([[nnoremap Q imapped<Esc>]])
    vim.cmd([[nnoremap <Plug>(probe) iplug<Esc>]])
    vim.fn.setline(1, {'one two', 'three'})
    vim.v.errmsg = ''
    local result = {pcall(vim.api.nvim_exec2, call, {output = true})}
    local queued = {vim.fn.getline(1, '$'), vim.fn.mode(1)}
    -- Run what was queued; an empty key string with "x" executes the typeahead.
    local flushed = {pcall(vim.fn.feedkeys, '', 'x')}
    return {result, queued, flushed, vim.fn.getline(1, '$'), vim.fn.mode(1), vim.g.probe_ran, vim.v.errmsg}
  end)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
