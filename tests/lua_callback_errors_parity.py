#!/usr/bin/env python3
"""An error in a Lua function that the editor calls reaches the caller as in nvim: value, text and traceback.

A Lua function comes to the editor in many places, and each has its own way with an error: it goes on to who called
(vim.lpeg, vim.mpack), it is caught and becomes the text of another one (vim.diff(), an autocommand), or it is only
told. rvim caught it where nvim lets it pass, so a message handler and debug.traceback() did not see the frames
below (#923), and a value that is no string had another text (#924).

Each place gets errors of every kind. It is asked by pcall(), by xpcall() with a traceback, from a coroutine, by
:try of Vim script and with nobody who catches it, where v:errmsg tells.
"""

from __future__ import annotations

import sys
from pathlib import Path

from _same_answers import compare, oracle_path

SCRIPT = r"""
set noswapfile shortmess+=aF
lua << EOF
local api, fn, lpeg = vim.api, vim.fn, vim.lpeg
local P, C, Cmt, Cf, Cg, Cb, Cs, Ct, Cc = lpeg.P, lpeg.C, lpeg.Cmt, lpeg.Cf, lpeg.Cg, lpeg.Cb, lpeg.Cs, lpeg.Ct, lpeg.Cc
local function shown(v)
  local ok, text = pcall(tostring, v)
  text = type(v) .. ' ' .. (ok and type(text) == 'string' and text or 'no text: ' .. type(text))
  return (text:gsub('0x%x+', 'PTR'):gsub('%z', '<NUL>'):gsub('\n', '\\n'):gsub('[^%s"<]*/lua/vim/', 'RT/'):gsub('(RT/treesitter/query.lua:)%d+', '%1'):gsub(vim.pesc(vim.uv.cwd()), 'WORK'))
end
local out = {}
local function add(...) out[#out + 1] = table.concat({ ... }, ' | ') end

fn.writefile({ 'return F()' }, 'call_f.lua')
fn.writefile({}, 'written')
vim.treesitter.language.add('lua', { path = 'PARSER' })
api.nvim_buf_set_lines(0, 0, -1, true, { 'one', 'two' })
-- Each place: what calls `f`.
local places = {
  { 'lpeg function capture', function(f) return lpeg.match(C(P('a')) / f, 'a') end },
  { 'lpeg match-time capture', function(f) return lpeg.match(Cmt(P('a'), f), 'a') end },
  { 'lpeg fold', function(f) return lpeg.match(Cf(C(P('a')) * C(P('b')), f), 'ab') end },
  { 'lpeg accumulator', function(f) return lpeg.match(C('a') * (C('b') % f), 'ab') end },
  { 'lpeg pattern function', function(f) return lpeg.match(P(f), 'a') end },
  { 'lpeg in a table', function(f) return lpeg.match(Ct(C('x') ^ 0 * (C('a') / f) * Cg(C('b'), 'n')), 'xxab') end },
  { 'lpeg in a substitution', function(f) return lpeg.match(Cs((P('a') / f + 1) ^ 0), 'bab') end },
  { 'lpeg in a string', function(f) return lpeg.match(C(C('a') / f) / '%1 %2', 'a') end },
  { 'lpeg nested', function(f) return lpeg.match(C('a') / function() return lpeg.match(Cmt('b', f), 'b') end, 'a') end },
  { 'lpeg query', function(f) return lpeg.match(C('a') / setmetatable({}, { __index = f }), 'a') end },
  { 'lpeg name', function(f) local m = { __eq = f } return lpeg.match(Cg(C('a'), setmetatable({ 1 }, m)) * Cb(setmetatable({ 2 }, m)), 'a') end },
  { 'lpeg grammar', function(f) return lpeg.match(P({ 'S', S = lpeg.V('T') ^ 1, T = Cmt(1, function(_, i) return i < 3 or f() end) }), 'aaaa') end },
  { 're', function(f) return vim.re.compile("{'a'} -> f 'b'", { f = f }):match('ab') end },
  { 're match time', function(f) return vim.re.compile("(. => f)*", { f = f }):match('ab') end },
  { 're gsub', function(f) return vim.re.gsub('ab', "'b'", f) end },
  { 'diff on_hunk', function(f) return vim.diff('a\nb\n', 'a\nc\n', { on_hunk = f }) end },
  { 'diff on_hunk second', function(f) local n = 0 return vim.diff('a\nb\nc\nd\ne\nf\ng\n', 'x\nb\nc\nd\ne\nf\ny\n', { ctxlen = 0, on_hunk = function() n = n + 1 if n == 2 then f() end end }) end },
  -- From here on the function is called by way of the editor.
  { 'buf_call', function(f) return api.nvim_buf_call(0, f) end },
  { 'win_call', function(f) return api.nvim_win_call(0, f) end },
  { '_with', function(f) return vim._with({ buf = 0 }, f) end },
  { '_with silent', function(f) return vim._with({ silent = true, noautocmd = true }, f) end },
  { 'autocommand', function(f) local id = api.nvim_create_autocmd('User', { pattern = 'X', callback = f }) local r = { pcall(api.nvim_exec_autocmds, 'User', { pattern = 'X' }) } api.nvim_del_autocmd(id) if not r[1] then error(r[2], 0) end end },
  { 'autocommand of a command', function(f) local id = api.nvim_create_autocmd('User', { pattern = 'X', callback = f }) local r = { pcall(vim.cmd, 'doautocmd User X') } api.nvim_del_autocmd(id) if not r[1] then error(r[2], 0) end end },
  { 'BufWritePre', function(f) local id = api.nvim_create_autocmd('BufWritePre', { callback = f }) local r = { pcall(vim.cmd, 'silent write! written') } api.nvim_del_autocmd(id) if not r[1] then error(r[2], 0) end end },
  { 'user command', function(f) api.nvim_create_user_command('Mine', f, { force = true }) vim.cmd('Mine') end },
  { 'user command by cmd', function(f) api.nvim_create_user_command('Mine', f, { force = true }) api.nvim_cmd({ cmd = 'Mine' }, {}) end },
  { 'command preview', function(f) api.nvim_create_user_command('Mine', print, { force = true, complete = f, nargs = '*' }) return fn.getcompletion('Mine ', 'cmdline') end },
  { 'mapping', function(f) vim.keymap.set('n', 'X', f) vim.cmd('normal X') end },
  { 'expression mapping', function(f) vim.keymap.set('n', 'X', f, { expr = true }) vim.cmd('normal X') end },
  { 'feedkeys', function(f) vim.keymap.set('n', 'X', f) api.nvim_feedkeys('X', 'xt', false) end },
  { 'vim.fn.map', function(f) return fn.map({ 1 }, f) end },
  { 'vim.fn.sort', function(f) return fn.sort({ 2, 1 }, f) end },
  { 'vim.fn.call', function(f) return fn.call(f, {}) end },
  { 'vim.fn.substitute', function(f) return fn.substitute('a', 'a', f, '') end },
  { 'v:lua', function(f) F = f return api.nvim_eval('v:lua.F()') end },
  { 'v:lua in :call', function(f) F = f vim.cmd('call v:lua.F()') end },
  { 'v:lua in execute', function(f) F = f return fn.execute('echo v:lua.F()') end },
  { 'luaeval', function(f) F = f return fn.luaeval('F()') end },
  { 'exec_lua', function(f) F = f return vim.api.nvim_exec2('lua F()', {}) end },
  { ':luado', function(f) F = f vim.cmd('luado F()') end },
  { 'luafile', function(f) F = f vim.cmd('luafile call_f.lua') end },
  { 'source', function(f) F = f vim.cmd('source call_f.lua') end },
  { 'require', function(f) F = f package.loaded.call_f = nil package.preload.call_f = function() return f() end return require('call_f') end },
  { 'vim.wait', function(f) return vim.wait(50, f, 5) end },
  { 'vim.tbl_map', function(f) return vim.tbl_map(f, { 1 }) end },
  { 'vim.iter', function(f) return vim.iter({ 1 }):map(f):totable() end },
  { 'json', function(f) return vim.json.encode(setmetatable({ 1 }, { __index = f, __len = f, __tostring = f, __call = f })) end },
  { 'mpack', function(f) return vim.mpack.encode(setmetatable({}, { __index = f, __len = f })) end },
  { 'mpack ext', function(f) return vim.mpack.Packer({ ext = { [getmetatable(vim.empty_dict()) or {}] = f } })(vim.empty_dict()) end },
  { 'conversion', function(f) return api.nvim_buf_set_var(0, 'x', setmetatable({ a = 1 }, { __index = f, __pairs = f })) end },
  { 'string.gsub', function(f) return (('a'):gsub('a', f)) end },
  { 'vim.schedule_wrap', function(f) return vim.schedule_wrap(f)() end },
  { 'tagfunc', function(f) F = f vim.bo.tagfunc = 'v:lua.F' local r = { pcall(fn.taglist, 'x') } vim.bo.tagfunc = '' if not r[1] then error(r[2], 0) end return r[2] end },
  { 'operatorfunc', function(f) F = f vim.o.operatorfunc = 'v:lua.F' vim.cmd('normal g@l') end },
  { 'foldexpr', function(f) F = f vim.wo.foldexpr = 'v:lua.F()' vim.wo.foldmethod = 'expr' local r = { pcall(fn.foldlevel, 1) } vim.wo.foldmethod = 'manual' if not r[1] then error(r[2], 0) end return r[2] end },
  { 'statusline', function(f) F = f return api.nvim_eval_statusline('%{v:lua.F()}', {}).str end },
  { 'indentexpr', function(f) F = f vim.bo.indentexpr = 'v:lua.F()' local r = { pcall(vim.cmd, 'normal ==') } vim.bo.indentexpr = '' if not r[1] then error(r[2], 0) end end },
  { 'treesitter predicate', function(f)
    vim.treesitter.query.add_predicate('mine?', f, { force = true })
    local q = vim.treesitter.query.parse('lua', '((identifier) @a (#mine? @a))') local tree = vim.treesitter.get_string_parser('x = 1', 'lua'):parse()[1]
    for _ in q:iter_captures(tree:root(), 'x = 1') do end
  end },
}
-- Each error; `f` raises it two frames down.
local values = {
  { 'text', function() error('boom', 0) end },
  { 'text with place', function() error('boom') end },
  { 'nil', function() error() end },
  { 'false', function() error(false) end },
  { 'number', function() error(4.5, 0) end },
  { 'table', function() error({ 1 }) end },
  { 'table with text', function() error(setmetatable({}, { __tostring = function() return 'a table' end })) end },
  { 'table with bad text', function() error(setmetatable({}, { __tostring = function() return {} end })) end },
  { 'table whose text fails', function() error(setmetatable({}, { __tostring = function() error('no text') end })) end },
  { 'userdata', function() error(newproxy()) end },
  { 'function', function() error(print) end },
  { 'NUL', function() error('bo\0om', 0) end },
  { 'lines', function() error('bo\nom', 0) end },
  { 'runtime error', function() local t = nil return t.x end },
  { 'of an api function', function() api.nvim_buf_get_lines(0, 5, 9, true) end },
  { 'of Vim script', function() vim.cmd('throw "thrown"') end },
  { 'yield', function() coroutine.yield(1) end },
}
local by_editor = false
for _, place in ipairs(places) do
  by_editor = by_editor or place[1] == 'buf_call'
  for _, value in ipairs(values) do
    -- An error in `__tostring` jumps over the frames of nvim, which are never ended then.
    if by_editor and value[1] == 'table whose text fails' then goto next end
    local function user_function() value[2]() return 1 end
    local function run() return (place[2](user_function)) end
    local name = place[1] .. ', ' .. value[1]
    local ok, e = pcall(run)
    add(name, 'pcall', tostring(ok), shown(e))
    ok, e = xpcall(run, function(e) return shown(e) .. ' ' .. debug.traceback('', 1) end)
    add(name, 'traceback', tostring(ok), shown(e))
    ok, e = xpcall(run, debug.traceback)
    add(name, 'bare traceback', tostring(ok), shown(e))
    local co = coroutine.create(run)
    ok, e = coroutine.resume(co)
    add(name, 'coroutine', tostring(ok), coroutine.status(co), shown(e), shown(debug.traceback(co)))
    -- nvim itself aborts there.
    if value[1] ~= 'table whose text fails' then
      Run = run
      fn.execute({ 'try', 'lua Run()', 'catch', 'let g:caught = [v:exception, v:throwpoint]', 'endtry' })
      add(name, 'caught by :try', shown(vim.inspect(vim.g.caught)))
      vim.g.caught = nil
      vim.v.errmsg = ''
      ok, e = pcall(fn.execute, 'lua Run()', 'silent!')
      add(name, 'nobody', tostring(ok), shown(e), shown(vim.v.errmsg))
      ok, e = pcall(fn.luaeval, 'Run()')
      add(name, 'luaeval', tostring(ok), shown(e))
    end
    ::next::
  end
  local ok, e = pcall(place[2], function() return 1 end)
  add(place[1], 'no error', tostring(ok), shown(e))
end
-- Nobody waits for these: the error is told.
local buffer
local function attached(options) buffer = api.nvim_create_buf(true, false) api.nvim_buf_attach(buffer, false, options) api.nvim_buf_set_lines(buffer, 0, -1, true, { 'x' }) end
local space = api.nvim_create_namespace('mine')
local told = {
  { 'schedule', function(f) vim.schedule(f) end },
  { 'defer_fn', function(f) vim.defer_fn(f, 1) end },
  { 'uv timer', function(f) local t = vim.uv.new_timer() t:start(1, 0, function() t:close() f() end) end },
  { 'uv async', function(f) local a a = vim.uv.new_async(function() a:close() f() end) a:send() end },
  { 'uv fs', function(f) vim.uv.fs_stat('.', f) end },
  { 'uv work', function(f) vim.uv.new_work(function() return 1 end, f):queue() end },
  { 'uv walk', function(f) local once vim.uv.walk(function() if not once then once = true f() end end) end },
  { 'timer_start', function(f) fn.timer_start(1, f) end },
  { 'on_lines', function(f) attached({ on_lines = f }) end },
  { 'on_bytes', function(f) attached({ on_bytes = f }) end },
  { 'on_changedtick', function(f) attached({ on_changedtick = f }) vim.fn.setbufvar(buffer, '&modified', 0) end },
  { 'on_detach', function(f) attached({ on_detach = f }) api.nvim_buf_delete(buffer, { force = true }) end },
  { 'on_reload', function(f) attached({ on_reload = f }) end },
  { 'on_key', function(f) vim.on_key(f, space) api.nvim_feedkeys('l', 'xt', false) vim.on_key(nil, space) end },
  { 'provider on_start', function(f) api.nvim_set_decoration_provider(space, { on_start = f }) vim.cmd('redraw!') api.nvim_set_decoration_provider(space, {}) end },
  { 'provider on_win', function(f) api.nvim_set_decoration_provider(space, { on_win = f }) vim.cmd('redraw!') api.nvim_set_decoration_provider(space, {}) end },
  { 'provider on_line', function(f) api.nvim_set_decoration_provider(space, { on_line = f }) vim.cmd('redraw!') api.nvim_set_decoration_provider(space, {}) end },
  { 'provider on_end', function(f) api.nvim_set_decoration_provider(space, { on_end = f }) vim.cmd('redraw!') api.nvim_set_decoration_provider(space, {}) end },
  { 'open_term', function(f) local b = api.nvim_create_buf(false, true) local c = api.nvim_open_term(b, { on_input = f }) api.nvim_chan_send(c, '\27[6n') end },
  { 'job on_stdout', function(f) fn.jobstart({ 'echo', 'x' }, { on_stdout = f }) end },
  { 'job on_exit', function(f) fn.jobstart({ 'true' }, { on_exit = f }) end },
  { 'dict watcher', function(f) F = f vim.cmd('let g:d = {} | call dictwatcheradd(g:d, "*", v:lua.F) | let g:d.a = 1') end },
  { 'print', function(f) print(setmetatable({}, { __tostring = f })) end },
  { 'nvim_echo', function(f) local v = setmetatable({}, { __tostring = f }) api.nvim_echo({ { tostring(v) } }, true, {}) end },
}
for _, place in ipairs(told) do
  for _, value in ipairs(values) do
    if value[1] ~= 'table whose text fails' then
      local called = 0
      local function user_function() called = called + 1 value[2]() end
      vim.cmd('silent! messages clear') vim.v.errmsg = ''
      Run = function() place[2](user_function) end
      local ok, e = pcall(fn.execute, 'lua Run()', 'silent!')
      vim.wait(400, function() return called > 0 end, 1) vim.wait(3)
      add(place[1] .. ', ' .. value[1], 'told', tostring(ok), shown(e), called > 0 and 'called' or 'not called', shown(vim.v.errmsg), shown(fn.execute('messages')))
      if buffer and api.nvim_buf_is_valid(buffer) then api.nvim_buf_delete(buffer, { force = true }) end
    end
  end
end
-- An error gives back what the match held, also when there are many.
local before = vim.uv.resident_set_memory()
local long = ('ab'):rep(2000)
for _ = 1, 1000 do
  pcall(lpeg.match, Ct((C('a') + C('b')) ^ 0) / function() error('x', 0) end, long)
end
add('memory', tostring(vim.uv.resident_set_memory() - before < 30e6), shown(lpeg.match(Cs(((P('a') / 'x') + 1) ^ 0), 'aba')))
vim.g.o = out
EOF
""".replace("PARSER", str(Path(oracle_path()).parents[1] / "lib/nvim/parser/lua.so"))

# An error in the `__tostring` of an error value goes to the function of the editor that Lua called last, and to no later
# one (#929). nvim leaves its own frames then as they are, so each way has an
# editor of its own, which ends at once.
LATE = r"""
set noswapfile shortmess+=aF
lua << EOF
local api, fn, uv = vim.api, vim.fn, vim.uv
local function f() error(setmetatable({}, { __tostring = function() error('no text', 0) end })) end
F = f
vim.g.Told = f
fn.mkdir('rt/autoload', 'p')
fn.writefile({ 'call v:lua.F()', 'let late#x = 1' }, 'rt/autoload/late.vim')
vim.opt.runtimepath:append(fn.getcwd() .. '/rt')
local function on(event, pattern) api.nvim_create_autocmd(event, { pattern = pattern, callback = f }) end
local function watch(scope) vim.cmd(('let %s:x = 1 | call dictwatcheradd(%s:, "x", g:Told)'):format(scope, scope)) end
local later = { function() return vim.g.none end, uv.now }
local others = {
  function() return api.nvim_eval('1 + 1') end, function() return fn.abs(-1) end, function() vim.v.errmsg = '' end,
  function() return vim.o.scrolloff end, function() return vim.regex('a'):match_str('a') end, function() print('x') end,
  function() return vim.wait(0) end,
}
local first, error_of_first = pcall(function() WAY end)
-- In nvim the callback of uv.run() has not ended, so that these are forbidden.
if not FAST then vim.list_extend(later, others) end
local out = { tostring(first) .. ' ' .. tostring(select(2, pcall(tostring, error_of_first))) }
for i, call in ipairs(later) do
  local ok, e = pcall(call)
  out[#out + 1] = i .. ' ' .. (ok and 'ok' or tostring(e))
end
local file = io.open('out', 'w')
file:write(table.concat(out, '\n'), '\n')
file:close()
os.exit(0)
EOF
"""
WAYS = [
    *(f"watch('{scope}') vim.{scope}.x = {value}" for scope in "gbwt" for value in ("2", "nil")),
    "vim.cmd('call dictwatcheradd(v:, \"statusmsg\", g:Told)') vim.v.statusmsg = 'a'",
    "return vim.g['late#x']",
    "return fn['late#f']()",
    "watch('g') api.nvim_set_var('x', 3)",
    "watch('b') fn.setbufvar(1, 'x', 3)",
    "on('FileType') vim.bo.filetype = 'mine'",
    "on('Syntax') vim.o.syntax = 'mine'",
    "on('FileType') vim.opt.filetype = 'mine'",
    "on('User') vim.cmd('doautocmd User X')",
    "on('User') vim.cmd.doautocmd('User X')",
    "on('User') api.nvim_exec_autocmds('User', { pattern = 'X' })",
    "on('BufEnter') api.nvim_set_current_buf(api.nvim_create_buf(true, false))",
    "on('BufNew') api.nvim_create_buf(true, false)",
    "on('WinEnter') api.nvim_open_win(0, true, { split = 'above' })",
    "api.nvim_buf_attach(0, false, { on_lines = f }) api.nvim_buf_set_lines(0, 0, -1, true, { 'x' })",
    "api.nvim_buf_attach(0, false, { on_bytes = f }) fn.setline(1, 'x')",
    "return api.nvim_eval('v:lua.F()')",
    "fn.timer_start(0, f) fn.wait(50, 0)",
    "vim.schedule(f) return vim.wait(50)",
    "return vim.wait(50, f)",
    "api.nvim_set_decoration_provider(1, { on_start = f }) vim.cmd('redraw!')",
    "vim.wo.statusline = '%{v:lua.F()}' api.nvim__redraw({ statusline = true, flush = true })",
    "on('DiagnosticChanged') vim.diagnostic.set(1, 0, { { lnum = 0, col = 0, message = 'x' } })",
    "local t = uv.new_timer() t:start(0, 0, function() t:close() f() end) for _ = 1, 50 do uv.run('nowait') uv.sleep(1) end",
]

if __name__ == "__main__":
    late = [LATE.replace("WAY", way).replace("FAST", str("uv.run" in way).lower()) for way in WAYS]
    sys.exit(max(compare(sys.argv, script, loud=True) for script in [*late, SCRIPT]))
