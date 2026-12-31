-- Controlled original function contracts through Native Ex execution.
local rows = {}
local function capture(code)
  local ok, result = pcall(vim.api.nvim_exec2, code, {output=true})
  rows[#rows+1] = {ok=ok, value=ok and result.output or tostring(result)}
end
for _, modifier in ipairs({'', 'silent ', 'keepjumps ', 'noautocmd ', 'vertical ', '2verbose '}) do
  capture('let g:exception_probe = []\n' .. modifier .. 'for i in range(3)\ncall add(g:exception_probe, i)\nendfor\necho g:exception_probe')
  capture('let i = 0\n' .. modifier .. 'while i < 3\nlet i += 1\nendwhile\necho i')
end
for _, value in ipairs({'42', '"é é"', '[1,2,3]', '{"key": "value"}'}) do
  capture('function! ExceptionProbe()\ntry\nreturn ' .. value .. '\nfinally\nlet g:exception_finally = 17\nendtry\nendfunction\necho ExceptionProbe() g:exception_finally')
  capture('function! ExceptionProbe()\ntry\nreturn ' .. value .. '\nfinally\nthrow "overridden"\nendtry\nendfunction\ntry\ncall ExceptionProbe()\ncatch\necho v:exception\nendtry')
end
for _, error in ipairs({'throw "message é"', 'echo undefined_exception_probe', 'execute "unknown_exception_probe"', 'echo 1[0]'}) do
  capture('try\n' .. error .. '\ncatch\necho v:exception\nfinally\necho "finally"\nendtry')
  capture('try\ntry\n' .. error .. '\ncatch\nthrow "nested"\nendtry\ncatch\necho v:exception\nendtry')
  capture(error)
end
for _, code in ipairs({
  'for i in [1,2,3]\ntry\nif i == 2\ncontinue\nendif\necho i\nfinally\necho "cleanup"\nendtry\nendfor',
  'while 1\ntry\nthrow "break"\ncatch\nbreak\nfinally\necho "cleanup"\nendtry\nendwhile',
  'for i in [1]\nendwhile', 'while 0\nendfor', 'if 0\nendwhile',
  'try\nthrow "final"\nfinally\necho "finally"\nendtry',
  'silent! throw "silent"\necho "after"',
  'try\nfor i in [1,2]\nthrow "unwind"\nendfor\ncatch\necho v:exception\nendtry'
}) do capture(code) end
for _, value in ipairs({'Vim', 'Vim:', 'Vim(', 'Vimx', '', 'é é', 'ordinary'}) do
  capture('try\nthrow ' .. vim.fn.string(value) .. '\ncatch\necho v:exception v:throwpoint len(v:stacktrace)\nendtry')
end
capture('try\nthrow "outer"\ncatch\necho v:exception\ntry\nthrow "inner"\ncatch\necho v:exception v:throwpoint\nendtry\necho v:exception\nendtry\necho string(v:exception) string(v:throwpoint)')
vim.fn.writefile({vim.json.encode(rows)}, assert(os.getenv('REOVIM_REPORT')))
vim.cmd('qa!')
