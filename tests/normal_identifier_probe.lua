-- Exercise the real Normal-mode identifier finder, including offsets in another window.
local ffi = require('ffi')
ffi.cdef[[
  extern void *curwin;
  void do_nv_ident(int, int);
  size_t find_ident_at_pos(void *, int, int, char **, int *, int);
  size_t find_ident_under_cursor(char **, int, int *);
]]
local report = {}
local examples = {
  '  dict.member[item[one]]->value',
  'x-y! a_b+c',
  '한글 café é 👩‍💻 tail',
  '  []->.  ',
  '',
}
vim.api.nvim_buf_set_lines(0, 0, -1, false, examples)
local win = ffi.C.curwin
local source = vim.api.nvim_get_current_win()
vim.cmd('vnew')
local alternate = vim.api.nvim_get_current_win()
local out, col = ffi.new('char *[1]'), ffi.new('int[1]')
local function record(len)
  len = tonumber(len)
  return {len, col[0], len > 0 and ffi.string(out[0], len) or '', vim.v.errmsg}
end
for _, keyword in ipairs({'@,48-57,_,192-255', '@,48-57,_,-,192-255'}) do
  for _, active in ipairs({source, alternate}) do
    vim.api.nvim_set_current_win(active)
    vim.bo.iskeyword = keyword
    for row, line in ipairs(examples) do
      for byte = 0, #line do
        local b = line:byte(byte + 1)
        if not b or b < 128 or b >= 192 then
          for flags = 1, 7 do
            vim.v.errmsg, col[0] = '', -1
            local len = ffi.C.find_ident_at_pos(win, row, byte, out, col, flags)
            report[#report + 1] = {keyword, active == source, row, byte, flags, record(len)}
            if active == source and b then
              vim.api.nvim_win_set_cursor(source, {row, byte})
              vim.v.errmsg, col[0] = '', -1
              local under = ffi.C.find_ident_under_cursor(out, flags, col)
              report[#report + 1] = {'cursor', row, byte, flags, record(under)}
            end
          end
        end
      end
    end
    -- Reset the source's table before searching it from a window with another table.
    if active == source then vim.bo.iskeyword = '@,48-57,_' end
  end
end
vim.api.nvim_set_current_win(source)
vim.api.nvim_buf_set_lines(0, 0, -1, false, {
  '// target', 'char *s = "target";', 'int /* target */ target;', 'return target;',
})
vim.api.nvim_win_set_cursor(source, {4, 9})
vim.cmd('normal! gD')
assert(vim.fn.line('.') == 3 and vim.fn.col('.') == 18, vim.inspect(vim.fn.getpos('.')))
report[#report + 1] = {'gD', vim.fn.getpos('.')}
vim.api.nvim_buf_set_lines(0, 0, -1, false, {'xword word', 'next word', 'word'})
vim.api.nvim_win_set_cursor(source, {1, 6})
ffi.C.do_nv_ident(string.byte('*'), 0)
assert(vim.fn.line('.') == 2 and vim.fn.col('.') == 6)
report[#report + 1] = {'*', vim.fn.getpos('.'), vim.fn.getreg('/')}
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
