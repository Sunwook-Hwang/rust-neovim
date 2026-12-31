-- Direct indentation/column owners on production buffers; no UI or timing.
jit.off()
local ffi = require('ffi')
ffi.cdef[[
extern void *curwin, *curbuf;
char *ml_get_buf(void *, int);
int get_breakindent_win(void *, char *);
int get_number_indent(int);
]]
local rows = {}
vim.wo.breakindent = true
vim.bo.formatlistpat = [[^\s*\d\+[.)]\s*]]
for _, text in ipairs({'', '    words', '\t12. words', '  12. 한글 é🙂',
    '\t\twords', '    12.\twords'}) do
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {text, 'next'})
  vim.api.nvim_win_set_cursor(0, {1, math.max(0, #text - 1)})
  for _, tabs in ipairs({'', '3,5'}) do
    vim.bo.tabstop = 4; vim.bo.vartabstop = tabs
    for _, number in ipairs({false, true}) do
      vim.wo.number = number; vim.wo.relativenumber = number
      for _, list in ipairs({false, true}) do
        vim.wo.list = list; vim.wo.listchars = 'tab:>-,trail:·'
        for _, options in ipairs({'', 'shift:2,min:2,sbr', 'list:2'}) do
          vim.wo.breakindentopt = options
          rows[#rows + 1] = {ffi.C.get_breakindent_win(ffi.C.curwin,
            ffi.C.ml_get_buf(ffi.C.curbuf, 1)), ffi.C.get_number_indent(1),
            vim.api.nvim_win_get_cursor(0), vim.fn.winsaveview()}
        end
      end
    end
  end
end
local f = assert(io.open(assert(os.getenv('REOVIM_REPORT')), 'w'))
f:write(vim.json.encode(rows)); f:close()
