-- `nvim_eval` fallback error formatting must match C's `%.*s` (256-byte cap +
-- closing quote) without panicking when `silent!` suppresses the inner Vim error.
local report = {}

local function eval_case(label, silent, expr)
  local ok, value
  if silent then
    _G._eval_expr = expr
    vim.cmd('silent! lua _G._eval_ok, _G._eval_val = pcall(vim.api.nvim_eval, _G._eval_expr)')
    ok, value = _G._eval_ok, _G._eval_val
  else
    ok, value = pcall(vim.api.nvim_eval, expr)
  end
  local text = type(value) == 'string' and value or vim.inspect(value)
  report[#report + 1] = {label, ok, #text, text}
end

for _, silent in ipairs({false, true}) do
  local prefix = silent and 'silent' or 'normal'
  for _, n in ipairs({0, 10, 255, 256, 257, 1000}) do
    eval_case(string.format('%s_invalid_%d', prefix, n), silent, string.rep('!', n))
  end
  eval_case(prefix .. '_valid_long', silent, string.rep(' ', 300) .. '1 + 2')
end

vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
