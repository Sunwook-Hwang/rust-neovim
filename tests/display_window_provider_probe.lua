-- Direct provider/window boundary contracts; no UI dispatch or timing.
jit.off()
local ffi = require('ffi')
ffi.cdef[[
extern void *curwin;
extern char decor_state[];
bool decor_redraw_reset(void *, void *);
void decor_providers_start(void);
void decor_providers_invoke_win(void *);
void decor_providers_invoke_end(void);
]]
local ns = vim.api.nvim_create_namespace('display-window-provider-contract')
local rows = {}
for _, text in ipairs({'', '    ascii\twords', '한글 é🙂', string.rep('long words ', 12)}) do
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {text, 'second', 'third'})
  for _, wrap in ipairs({false, true}) do
    vim.wo.wrap = wrap
    for _, number in ipairs({false, true}) do
      vim.wo.number = number
      for line = 1, 3 do
        vim.api.nvim_win_set_cursor(0, {line, 0})
        for _, enabled in ipairs({false, true}) do
          local calls = {}
          vim.api.nvim_set_decoration_provider(ns, {
            on_start = function() return true end,
            on_win = function(_, win, buf, top, bottom)
              calls[#calls + 1] = {win, buf, top, bottom}
              return enabled
            end,
          })
          vim.api.nvim_buf_clear_namespace(0, ns, 0, -1)
          vim.api.nvim_buf_set_extmark(0, ns, line - 1, 0,
            {sign_text = '!', sign_hl_group = 'ErrorMsg'})
          ffi.C.decor_providers_start()
          for _ = 1, 2 do
            ffi.C.decor_redraw_reset(ffi.C.curwin, ffi.C.decor_state)
            ffi.C.decor_providers_invoke_win(ffi.C.curwin)
          end
          ffi.C.decor_providers_invoke_end()
          assert(#calls == 2, 'both provider window invocations must run')
          rows[#rows + 1] = {calls = calls, view = vim.fn.winsaveview(),
            cursor = vim.api.nvim_win_get_cursor(0)}
        end
      end
    end
  end
end
vim.api.nvim_set_decoration_provider(ns, {})
local f = assert(io.open(assert(os.getenv('REOVIM_REPORT')), 'w'))
f:write(vim.json.encode(rows)); f:close()
