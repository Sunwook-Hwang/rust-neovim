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
local diagnostic_file = assert(os.getenv('REOVIM_FIXTURE')) .. '/verbose.log'
for _, code in ipairs({
  'function! PendingProbe()\ntry\nreturn 42\nfinally\nreturn 24\nendtry\nendfunction\necho PendingProbe()',
  'function! PendingProbe()\ntry\nreturn [1,2]\nfinally\nlet g:pending_seen = 1\nendtry\nendfunction\necho PendingProbe()',
  'try\nthrow "original"\nfinally\nthrow "replacement"\nendtry',
  'try\necho undefined_pending_error\nfinally\necho "finally"\nendtry',
  'for i in [1,2]\ntry\ncontinue\nfinally\necho "continue"\nendtry\nendfor',
  'while 1\ntry\nbreak\nfinally\necho "break"\nendtry\nendwhile'
}) do
  vim.fn.writefile({}, diagnostic_file)
  vim.o.verbosefile = diagnostic_file
  vim.o.verbose = 15
  capture(code)
  vim.o.verbose = 0
  vim.o.verbosefile = ''
  rows[#rows+1] = {diagnostics=vim.fn.readfile(diagnostic_file, 'b')}
end
for _, action in ipairs({'continue', 'break', 'throw "nested"'}) do
  capture('try\nfor i in [1,2,3]\ntry\n' .. action .. '\nfinally\necho "cleanup"\nendtry\nendfor\ncatch\necho v:exception\nendtry')
end
for _, silent in ipairs({'', 'silent! '}) do
  capture(silent .. 'try\ntry\necho undefined_cleanup_error\ncatch\necho "caught"\nendtry\nfinally\necho "finally"\nendtry\necho "after"')
end
local group = vim.api.nvim_create_augroup('CleanupContractProbe', {clear=true})
for _, closing_error in ipairs({false, true}) do
  for _, caught_error in ipairs({false, true}) do
    vim.api.nvim_clear_autocmds({group=group})
    vim.cmd('silent! only!')
    vim.cmd('enew!')
    local failed_path = assert(os.getenv('REOVIM_FIXTURE')) .. '/read-' .. tostring(closing_error) .. '-' .. tostring(caught_error) .. '.cleanup-fixture'
    vim.fn.writefile({'fixture'}, failed_path)
    vim.g.cleanup_closed = 0
    vim.api.nvim_create_autocmd('BufReadCmd', {group=group, pattern='*.cleanup-fixture', command='throw "read-failure"'})
    vim.api.nvim_create_autocmd('WinClosed', {group=group, pattern='*', command='let g:cleanup_closed += 1' .. (closing_error and ' | throw "close-failure"' or '')})
    local command = 'split! ' .. vim.fn.fnameescape(failed_path)
    capture(caught_error and ('try\n' .. command .. '\ncatch\necho v:exception\nendtry') or command)
    rows[#rows+1] = {closed=vim.g.cleanup_closed, windows=#vim.api.nvim_list_wins()}
  end
end
vim.api.nvim_del_augroup_by_id(group)
-- Ex command controller contracts: branch/loop/error/skip boundaries.
for _, condition in ipairs({'0', '1', 'v:false', 'v:true', '[]', '[1]', 'undefined_command_condition'}) do
  capture('if ' .. condition .. '\necho "if"\nelseif 1\necho "elseif"\nelse\necho "else"\nendif')
  capture('if 0\nif ' .. condition .. '\necho "skipped"\nendif\nendif\necho "after"')
end
for _, expression in ipairs({'42', '"é é"', '[1,2]', '{"key": 3}', '0z010203', 'undefined_command_expression'}) do
  capture('eval ' .. expression .. '\necho "after"')
  capture('if 0\neval ' .. expression .. '\nendif\necho "after"')
end
for _, container in ipairs({'[]', '[1,2,3]', '0z', '0z010203', '"é é"', '{}', '42', 'undefined_command_container'}) do
  capture('let g:command_items = []\nfor item in ' .. container .. '\ncall add(g:command_items, item)\nendfor\necho g:command_items')
end
for _, code in ipairs({
  'endif', 'else', 'elseif 1', 'continue', 'break', 'endwhile', 'endfor', 'endfunction',
  'if 1\nelse\nelse\nendif', 'if 1\nelse\nelseif 1\nendif',
  'if 0\nelseif\nendif', 'if 0\nelseif " comment\nendif',
  'if 0\nthrow\nendif\necho "after"',
  'throw',
  'let g:command_i = 0\nwhile g:command_i < 4\nlet g:command_i += 1\nif g:command_i == 2\ncontinue\nendif\nif g:command_i == 3\nbreak\nendif\necho g:command_i\nendwhile\necho g:command_i',
  'silent! try\nthrow "silent command"\nfinally\necho "cleanup"\nendtry\necho "after"'
}) do capture(code) end
-- Catch pattern parsing and finally/endtry pending-state boundaries.
for _, pattern in ipairs({'', '/ordinary/', '/missing/', '/^ordinary$/', '/é/', '/[/', '/ordinary/ trailing', '/ordinary/ | echo "next"', '/ordinary'}) do
  capture('try\nthrow "ordinary é"\ncatch ' .. pattern .. '\necho "caught"\nfinally\necho "finally"\nendtry')
  capture('if 0\ntry\nthrow "ordinary é"\ncatch ' .. pattern .. '\necho "skipped"\nfinally\necho "skipped finally"\nendtry\nendif\necho "after"')
end
for _, code in ipairs({
  'catch', 'finally', 'endtry',
  'try\nfinally\ncatch\nendtry', 'try\nfinally\nfinally\nendtry',
  'try\nif 1\nfinally\necho "finally"\nendtry',
  'try\nwhile 1\ncatch\necho "catch"\nendtry',
  'try\nif 1\nendtry',
  'try\nthrow "first"\ncatch /first/\necho v:exception\ncatch\necho "second"\nendtry',
  'try\nthrow "first"\ncatch /first/\nthrow "replacement"\nfinally\necho "finally"\nendtry',
  'try\nthrow "first"\nfinally\necho "finally"\nendtry',
  'function! TryReturnProbe()\ntry\nreturn 17\nfinally\necho "finally"\nendtry\nendfunction\necho TryReturnProbe()',
  'function! TryReturnProbe()\ntry\nreturn [1,2]\nfinally\nthrow "replaced return"\nendtry\nendfunction\ntry\ncall TryReturnProbe()\ncatch\necho v:exception\nendtry',
  'let g:try_i = 0\nwhile g:try_i < 3\nlet g:try_i += 1\ntry\ncontinue\nfinally\necho g:try_i\nendtry\nendwhile',
  'while 1\ntry\nbreak\nfinally\necho "finally break"\nendtry\nendwhile'
}) do capture(code) end
local finish_path=assert(os.getenv('REOVIM_FIXTURE')) .. '/finish-try.vim'
vim.fn.writefile({'try','finish','finally','let g:try_finish = "finally"','endtry','let g:try_finish = "wrong"'},finish_path)
capture('let g:try_finish = "initial"\nsource ' .. vim.fn.fnameescape(finish_path) .. '\necho g:try_finish')
vim.fn.writefile({vim.json.encode(rows)}, assert(os.getenv('REOVIM_REPORT')))
vim.cmd('qa!')
