local buf = vim.api.nvim_get_current_buf()
vim.cmd('sign define Probe text=P')
vim.fn.sign_place(1, '', 'Probe', buf, { lnum = 1 })

local function heading()
  local output = vim.api.nvim_exec2('sign place buffer=' .. buf, { output = true }).output
  return vim.split(output, '\n', { plain = true })[2]
end

assert(heading() == 'Signs for [NULL]:', heading())
vim.cmd('file named-sign-buffer')
assert(heading() == 'Signs for named-sign-buffer:', heading())
