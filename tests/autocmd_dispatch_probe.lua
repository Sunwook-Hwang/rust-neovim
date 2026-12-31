-- Editor-level dispatch scenarios for the removed DispatchHost callbacks (apply,
-- should_abort, state, completing, response, termresponse, set_ignore, message) and the kept
-- `aborting` gate. The same script runs on the C and the Rust editor.
local P = dofile(os.getenv('REOVIM_CONTRACT_PRELUDE'))
local ffi = require('ffi')
ffi.cdef([[
void block_autocmds(void);void unblock_autocmds(void);bool is_autocmd_blocked(void);
bool trigger_cursorhold(void);bool has_cursorhold(void);
char *au_event_disable(char*);void au_event_restore(char*);
typedef struct {char*data;size_t size;}ContractString;void do_termresponse_autocmd(ContractString);
]])
local function add(event, opts)
  opts = opts or {}
  vim.api.nvim_create_autocmd(event, {
    group = P.group, pattern = opts.pattern or '*', once = opts.once, nested = opts.nested,
    command = opts.command,
    callback = (not opts.command) and function(args)
      P.trace(args.event, args.match, vim.v.termresponse)
    end or nil,
  })
end
-- message: E217 and "No matching autocommands", with and without a group.
for _, arg in ipairs({ '*', '* x', 'User nothing', 'contract User nothing', 'BufEnter',
                       'User,BufEnter x', 'Unknown x', 'User x | let g:next = 1' }) do
  P.record('doautocmd ' .. arg, function()
    P.reset(); add('User', { pattern = 'x' }); vim.g.next = 0
    return { P.ex('doautocmd ' .. arg), P.ex('doautocmd <nomodeline> ' .. arg), vim.g.next }
  end)
end
-- apply / aborting: doautocmd inside an `abort` function after an error in the autocmd.
vim.cmd([[
function! ContractAbort() abort
  doautocmd User boom
  let g:after = 1
endfunction
]])
for _, command in ipairs({ 'echoerr "inner"', 'throw "inner"', 'let g:ok = 1', 'call NoSuch()' }) do
  P.record('abort ' .. command, function()
    P.reset(); add('User', { pattern = 'boom', command = command }); vim.g.after = 0
    local ok, err = pcall(vim.fn.ContractAbort)
    return { ok, (tostring(err):gsub('^.-:%d+: ', '')), vim.g.after }
  end)
end
-- state / completing: the CursorHold gates in Normal mode (no completion active).
for _, event in ipairs({ 'CursorHold', 'CursorHoldI', 'User' }) do
  P.record('cursorhold ' .. event, function()
    P.reset(); add(event)
    return { ffi.C.has_cursorhold(), ffi.C.trigger_cursorhold(), vim.fn.mode() }
  end)
end
-- response / termresponse: the TermResponse replay on unblock reads v:termresponse.
for depth = 0, 2 do
  for _, sequence in ipairs({ '\27P1+r', 'response-目录', '' }) do
    P.record('termresponse ' .. depth .. ' ' .. sequence, function()
      P.reset(); add('TermResponse', { nested = true })
      for _ = 1, depth do ffi.C.block_autocmds() end
      local text = ffi.new('char[?]', #sequence + 1, sequence)
      ffi.C.do_termresponse_autocmd(ffi.new('ContractString', { text, #sequence }))
      local during = vim.g.trace
      for _ = 1, depth do ffi.C.unblock_autocmds() end
      return { during, vim.v.termresponse, ffi.C.is_autocmd_blocked() }
    end)
  end
end
-- set_ignore: au_event_disable / au_event_restore through 'eventignore'.
for _, ignore in ipairs({ '', 'User', 'all', 'BufEnter,User' }) do
  for _, what in ipairs({ ',User', ',FileType', '' }) do
    P.record('ignore ' .. ignore .. ' ' .. what, function()
      P.reset(); vim.o.eventignore = ignore
      local old = ffi.C.au_event_disable(ffi.new('char[?]', #what + 1, what))
      local saved, during = ffi.string(old), vim.o.eventignore
      add('User'); vim.api.nvim_exec_autocmds('User', { pattern = 'x' })
      ffi.C.au_event_restore(old)
      return { saved, during, vim.o.eventignore }
    end)
  end
end
P.finish()
