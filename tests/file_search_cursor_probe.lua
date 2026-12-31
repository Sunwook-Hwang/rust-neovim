local ffi = require('ffi')
ffi.cdef[[
char *file_name_in_line(char *, int, int, int, char *, int32_t *);
char *file_name_at_cursor(int, int, int32_t *);
char *find_file_name_in_path(char *, size_t, int, long, char *);
char *grab_file_name(int, int32_t *);
void xfree(void *);
extern int emsg_silent;
]]
local C, rows = ffi.C, {}
local old, temp = vim.fn.getcwd(), vim.fn.tempname()
vim.fn.mkdir(temp .. '/one', 'p')
vim.fn.mkdir(temp .. '/two', 'p')
vim.api.nvim_set_current_dir(temp)
local cwd = vim.uv.cwd()
for _, name in ipairs({ 'one/dup', 'two/dup', 'one/target', 'one/space name', 'two/reference', 'one/note.h' }) do
  vim.fn.writefile({}, name)
end
local function buffer(s) return ffi.new('char[?]', #s+1, s) end
local function copy(p)
  if p == nil then return false end
  local s = ffi.string(p):gsub(vim.pesc(cwd), '<cwd>')
  C.xfree(p)
  return s
end
vim.cmd.edit('two/reference')
vim.bo.path = 'one,two'
vim.bo.suffixesadd = '.h'
vim.cmd([[
  function! SearchProbeInclude()
    let g:search_probe_seen = add(g:search_probe_seen, v:fname)
    return v:fname ==# 'alias' ? 'target' : v:fname
  endfunction
]])
C.emsg_silent = C.emsg_silent + 1
for _, expr in ipairs({ '', 'SearchProbeInclude()' }) do
  vim.bo.includeexpr = expr
  for _, flags in ipairs({ 0, 1, 2, 3, 4, 6, 8, 10, 14, 18, 32+2 }) do
    for _, count in ipairs({ 1, 2, 3 }) do
      for _, str in ipairs({ 'dup', 'alias', 'target', 'note', 'file:/one/target', [[space\ name]], 'absent', '' }) do
        vim.g.search_probe_seen = {}
        vim.v.errmsg = ''
        local s = str .. ' trailing'
        local p = buffer(s)
        local result = copy(C.find_file_name_in_path(p, #str, flags, count, buffer(cwd .. '/two/reference')))
        rows[#rows+1] = { 'find', expr, flags, count, str, result, ffi.string(p), vim.v.errmsg, vim.g.search_probe_seen, vim.v.fname }
      end
    end
  end
end
vim.bo.includeexpr = ''
for _, str in ipairs({ '  ((foo.txt)),', 'dup:123', 'target line 14', 'target | 28', 'target. 5', '...', '..',
                       [[a\ space tail]], 'http://example.test:80/a?b=c&d=e', [[file:/C:/dir/a]],
                       '한글/é.txt:42', '  !!!  ', 'note:9999999999999999999999999' }) do
  for _, col in ipairs({ 0, math.floor(#str/2), math.max(#str-1,0), #str }) do
    for _, flags in ipairs({ 0, 1, 4, 2, 6, 8 }) do
      vim.v.errmsg = ''
      local n = ffi.new('int32_t[1]', -7)
      local s = buffer(str)
      local result = copy(C.file_name_in_line(s, col, flags, 1, nil, n))
      rows[#rows+1] = { 'line', str, col, flags, result, tonumber(n[0]), ffi.string(s), vim.v.errmsg }
    end
  end
end
for _, str in ipairs({ 'target:53', 'dup line 12', 'absent:4', 'dup' }) do
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { str, 'other' })
  vim.api.nvim_win_set_cursor(0, {1, 0})
  for count=1,2 do
    local n = ffi.new('int32_t[1]', -8)
    rows[#rows+1] = { 'cursor', str, count, copy(C.file_name_at_cursor(6, count, n)), tonumber(n[0]) }
  end
  for _, movement in ipairs({ '', 've', 'vj' }) do
    vim.api.nvim_win_set_cursor(0, {1, 0})
    if movement ~= '' then vim.cmd('normal! ' .. movement) end
    local n = ffi.new('int32_t[1]', -9)
    vim.v.errmsg = ''
    local result = copy(C.grab_file_name(1,n))
    rows[#rows+1] = { 'grab', str, movement, result, tonumber(n[0]), vim.v.errmsg }
    vim.cmd('execute "normal! \\<Esc>"')
  end
end
C.emsg_silent = C.emsg_silent - 1
vim.api.nvim_set_current_dir(old)
vim.fn.delete(temp, 'rf')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
