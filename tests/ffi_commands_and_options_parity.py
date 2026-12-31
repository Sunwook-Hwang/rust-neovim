#!/usr/bin/env python3
"""Ex commands, option callbacks and name getters that nvim exports are C functions in rvim too, also those whose
callers in rvim are all Rust: a plugin passes nvim's `exarg_T`, `optset_T` or `expand_T` through LuaJIT's `ffi.C`.

usage: ffi_commands_and_options_parity.py <binary>
"""

import sys

from ffi_owned_memory_parity import main

SCRIPT = r"""
local ffi = require('ffi')
ffi.cdef [[
typedef struct { char *arg; void *args, *arglens; size_t argc; char *nextcmd, *cmd; void *cmdlinep, *tofree;
  int cmdidx; uint32_t argt; int skip, forceit, addr_count; int32_t line1, line2; int addr_type, flags; char *do_ecmd_cmd;
  int32_t do_ecmd_lnum; int append, usefilter, amount, regname, force_bin, read_edit, mkdir_p, force_ff, force_enc, bad_char, useridx;
  char *errmsg; char *(*ea_getline)(int, void *, int, bool); void *cookie, *cstack; } t_command;
typedef struct { void *varp; int idx, flags; uint64_t old[2], new[2]; bool checked, changed, chartab;
  char *errbuf; size_t errbuflen; void *win, *buf; } t_option;
char *xstrdup(const char *);
void ex_let(t_command *); void ex_unlet(t_command *); void ex_lockvar(t_command *); void ex_debuggreedy(t_command *);
void ex_breakadd(t_command *); void ex_breakdel(t_command *); void ex_breaklist(t_command *); void ex_debug(t_command *);
char *get_profile_name(void *, int); char *get_syntax_name(void *, int); char *get_syntime_arg(void *, int);
char *expand_get_event_name(void *, int); char *expand_get_augroup_name(void *, int);
const char *did_set_runtimepackpath(t_option *); const char *did_set_quickfixtextfunc(t_option *); const char *did_set_operatorfunc(t_option *);
const char *did_set_completefunc(t_option *); const char *did_set_omnifunc(t_option *); const char *did_set_thesaurusfunc(t_option *);
const char *did_set_tagfunc(t_option *); const char *did_set_findfunc(t_option *); const char *did_set_langmap(t_option *);
extern void *curbuf, *curwin;
]]
local C = ffi.C
-- nvim's numbers of the commands (CMD_index)
local index = { let = 231, const = 99, unlet = 498, lockvar = 256, unlockvar = 499, breakadd = 35, breakdel = 36, breaklist = 37, debug = 111, debuggreedy = 112, profile = 332, profdel = 333 }
io.stdout:setvbuf('no')
local function say(...) io.write(table.concat(vim.tbl_map(tostring, { ... }), ' '), '\n') end
local function text(p) return p ~= nil and vim.inspect(ffi.string(p)) or 'nil' end
local function command(name, arg, set, lines)
  local e, keep = ffi.new('t_command'), ffi.new('char[?]', #arg + 1, arg)
  local whole = ffi.new('char[?]', #arg + 8, '   let ' .. arg) keep = whole + 7
  local line = ffi.new('char *[1]', ffi.cast('char *', whole)) e.cmdlinep = line
  e.arg, e.cmd, e.cmdidx = keep, whole + 3, index[name]
  for k, v in pairs(set or {}) do e[k] = v end
  local get = lines and ffi.cast('char *(*)(int, void *, int, bool)', function() local line = table.remove(lines, 1) return line and C.xstrdup(line) or nil end)
  e.ea_getline = get
  vim.v.errmsg = '' vim.cmd 'redir => g:messages'
  C[({ const = 'ex_let', unlockvar = 'ex_lockvar', profile = 'ex_breakadd', profdel = 'ex_breakdel' })[name] or ('ex_' .. name)](e)
  vim.cmd 'redir END' if get then get:free() end
  say(name, vim.inspect(arg), e.nextcmd ~= nil and tonumber(e.nextcmd - keep) or 'nil', text(e.nextcmd), vim.inspect(vim.v.errmsg), vim.inspect(vim.g.messages))
end
command('let', 'g:a = 1 + 2 | echo 3') say(vim.g.a)
command('let', 'g:a += 4') say(vim.g.a)
command('let', '[g:b, g:c] = ["x", [1]]') say(vim.g.b, vim.inspect(vim.g.c))
command('let', 'g:a = 9', { skip = 1 }) say(vim.g.a)
command('let', 'g:d =<< trim END', {}, { '  one', '    two', 'END', 'left' }) say(vim.inspect(vim.g.d))
command('let', 'g:d =<< END')
command('let', 'g:a = nothing_here')
command('const', 'g:k = 5') command('let', 'g:k = 6') say(vim.g.k)
command('lockvar', '1 g:c | next') command('let', 'g:c = 1') command('unlockvar', 'g:c') command('let', 'g:c = 1') say(vim.g.c)
command('unlet', 'g:a g:b|x') say(vim.g.a, vim.g.b) command('unlet', 'g:none') command('unlet', 'g:none', { forceit = 1 })
command('debuggreedy', '', { addr_count = 1, line2 = 1 })
command('breakadd', 'func 3 Foo') command('breakadd', 'nonsense') command('breaklist', '') command('breakdel', '*') command('breakdel', '7')
command('let', '[g:b g:c') command('let', 'g:c g:none')
for _, name in ipairs { 'get_profile_name', 'get_syntax_name', 'get_syntime_arg', 'expand_get_event_name' } do
  for _, i in ipairs { 0, 1, 3, 999 } do say(name, i, text(C[name](ffi.new('char[4096]'), i))) end
end
vim.cmd 'augroup One | augroup END'
say(text(C.expand_get_augroup_name(ffi.new('char[4096]'), 0)) ~= 'nil')
vim.cmd 'syntax cluster Mine contains=Other | syntax cluster Other contains=Mine' vim.fn.getcompletion('syntax cluster ', 'cmdline') vim.fn.getcompletion('syntax list @', 'cmdline')
do local xp = ffi.new('char[4096]') say('cluster', text(C.get_syntax_name(xp, 0)), text(C.get_syntax_name(xp, 1)), text(C.get_syntax_name(xp, 9))) end
for _, name in ipairs { 'runtimepackpath', 'quickfixtextfunc', 'operatorfunc' } do say(name, text(C['did_set_' .. name](nil))) end
-- `given`: the caller fills in the new value, as nvim does; some callbacks take it from there and not from the option
local function option(name, value, scope, given)
  vim.cmd('noautocmd silent! set ' .. name .. '=')
  local o, room = ffi.new('t_option'), ffi.new('char[200]')
  o.flags, o.buf, o.win, o.errbuf, o.errbuflen = scope, C.curbuf, C.curwin, room, 80
  local own = ffi.new('char *[1]', C.xstrdup(value)) o.varp = own
  if given then o.new[0], o.new[1] = ffi.cast('uint64_t', ffi.cast('uintptr_t', own[0])), #value end
  pcall(vim.api.nvim_set_option_value, name, value, { scope = scope == 2 and 'local' or nil })
  if value:find 'Gone' then vim.cmd 'delfunction! Gone' end
  local stored = vim.api.nvim_get_option_value(name, {})
  vim.v.errmsg = '' local result = C['did_set_' .. name](o)
  say(name, value, scope, given or false, vim.inspect(stored), text(result), text(room), result == room, vim.inspect(vim.v.errmsg))
end
for _, scope in ipairs { 0, 2 } do
  for _, name in ipairs { 'completefunc', 'omnifunc', 'thesaurusfunc', 'tagfunc', 'findfunc' } do option(name, 'Some', scope) option(name, "function('Some')", scope) option(name, '', scope)
    vim.cmd 'function! Gone(...)\nendfunction' option(name, "function('Gone')", scope)
    for _, value in ipairs { 'Some', "function('Some')", 's:Some', '', '{', "function('Gone')", "funcref('Gone')", '{-> Gone()}' } do
      vim.cmd 'function! Gone(...)\nendfunction' option(name, value, scope, true)
    end
  end
end
for _, value in ipairs { 'ab', 'a', 'a;b', 'ab;cd', 'aé' } do option('langmap', value, 0) end
"""

if __name__ == "__main__":
    sys.exit(main(SCRIPT, 250))
