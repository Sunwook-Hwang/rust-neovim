local ffi = require('ffi')
ffi.cdef[[
  int do_source(char *name, bool check_other, int is_vimrc, int *ret_sid);
  int do_source_str(const char *text, char *name);
  int strcasecmp(const char *left, const char *right);
  int _stricmp(const char *left, const char *right);
]]
local api, fn = vim.api, vim.fn
local root, rows = fn.tempname(), {}
fn.mkdir(root, 'p')
local function file(name, lines)
  local path = root .. '/' .. name
  fn.writefile(lines, path)
  return path
end
local function equal(name, actual, expected)
  assert(vim.deep_equal(actual, expected),
    ('%s: expected %s, got %s'):format(name, vim.inspect(expected), vim.inspect(actual)))
  rows[#rows + 1] = {name, actual}
end
local function source(path, alternate, sid, vimrc)
  return ffi.C.do_source(ffi.new('char[?]', #path + 1, path), alternate or false, vimrc or 0, sid)
end

local events = {}
api.nvim_create_autocmd({'SourcePre', 'SourcePost'}, {
  pattern = '*',
  callback = function(ev)
    events[#events + 1] = ev.event .. ':' .. fn.fnamemodify(ev.file, ':t')
  end,
})
local child = file('child.vim', {
  'let s:value = 17',
  'call add(g:frames, [s:value, expand("<sfile>:t"), expand("<slnum>")])',
  'finish', 'let g:unexpected = 1',
})
local parent = file('parent.vim', {
  'let s:value = 3',
  'let g:frames = []',
  'execute "source " .. fnameescape(g:child_file)',
  'call add(g:frames, [s:value, expand("<sfile>:t"), expand("<slnum>")])',
})
vim.g.child_file = child
local sid = ffi.new('int[1]')
equal('first source', source(parent, false, sid), 1)
equal('new script ID', sid[0] > 0, true)
equal('nested frames', vim.g.frames, {{17, 'child.vim', '2'}, {3, 'parent.vim', '4'}})
equal('finish', vim.g.unexpected == nil, true)
equal('nested events', events, {'SourcePre:parent.vim', 'SourcePre:child.vim', 'SourcePost:child.vim', 'SourcePost:parent.vim'})
events = {}
local again = ffi.new('int[1]')
equal('cached source', source(parent, false, again), 1)
equal('cached ID', again[0], sid[0])
equal('cached source events', events, {})

local virtual = root .. '/virtual.vim'
api.nvim_create_autocmd('SourceCmd', {pattern = 'virtual.vim', callback = function()
  events[#events + 1] = 'SourceCmd:virtual.vim'
end})
equal('virtual source', source(virtual), 1)
equal('virtual events', events, {'SourceCmd:virtual.vim', 'SourcePost:virtual.vim'})
events = {}
api.nvim_create_autocmd('SourceCmd', {pattern = 'broken.vim', command = "throw 'engine-abort'"})
local handled, failure = pcall(vim.cmd.source, fn.fnameescape(root .. '/broken.vim'))
equal('aborted SourceCmd', not handled and tostring(failure):find('E484', 1, true) ~= nil, true)
equal('aborted SourceCmd events', events, {})
equal('missing file', source(root .. '/missing'), 0)
equal('missing events', events, {'SourcePre:missing'})
equal('directory', source(root), 0)

file('_nvimrc', {'let g:alternate = 41'})
equal('missing rc ordinary lookup', source(root .. '/.nvimrc'), 0)
equal('alternate rc', source(root .. '/.nvimrc', true, nil, 1), 1)
equal('alternate rc content', vim.g.alternate, 41)
file('.EXRC', {'let g:alternate += 1'})
equal('alternate rc reverse and mixed case', source(root .. '/_EXRC', true), 1)
equal('alternate exrc content', vim.g.alternate, 42)
file('_NVIMRC', {'let g:upper_rc = 1'})
local saved_locale = os.setlocale(nil, 'ctype')
local cmp = jit.os == 'Windows' and ffi.C._stricmp or ffi.C.strcasecmp
for _, locale in ipairs({'C', 'tr_TR.ISO8859-9', 'tr_TR.UTF-8', 'Turkish_Turkey.1254'}) do
  if os.setlocale(locale, 'ctype') then
    local found = cmp('NVIMRC', 'nvimrc') == 0 and 1 or 0
    equal('RC matching under ' .. locale, source(root .. '/.NVIMRC', true), found)
  end
end
assert(os.setlocale(saved_locale, 'ctype'))
vim.env.RVI_ENGINE_DIR = root
file('bom file.vim', {'\239\187\191let g:bom = "한글"'})
equal('expanded path with UTF-8 BOM', source('$RVI_ENGINE_DIR/bom file.vim'), 1)
equal('BOM content', vim.g.bom, '한글')

events = {}
equal('string source', ffi.C.do_source_str('let g:from_string = 5\nfinish\nlet g:from_string = 8',
    ffi.new('char[16]', 'source-string')), 1)
equal('string finish', vim.g.from_string, 5)
equal('string events', events, {})
vim.cmd([[
  function! EngineScope(path)
    let local = 99
    execute 'source ' .. fnameescape(a:path)
    return local
  endfunction
]])
local scope = file('scope.vim', {'let g:inside = exists("l:local")'})
equal('saved function locals', fn.EngineScope(scope), 99)
equal('script local isolation', vim.g.inside, 0)

local lua = file('script.lua', {'vim.g.lua_source = 7', 'vim.cmd("let g:lua_inner = 9")'})
equal('Lua file', source(lua), 1)
equal('Lua file result', {vim.g.lua_source, vim.g.lua_inner}, {7, 9})

local function buffer(ft, name, lines)
  vim.cmd.enew({bang = true})
  if name then api.nvim_buf_set_name(0, root .. '/' .. name) end
  vim.bo.filetype = ft
  api.nvim_buf_set_lines(0, 0, -1, false, lines)
end
buffer('vim', 'buffer.vim', {'let g:range = 1', 'let g:range = str2nr(expand("<slnum>"))', 'let g:range = -1'})
vim.cmd('2source')
equal('Vimscript buffer range line number', vim.g.range, 2)
buffer('lua', nil, {'vim.g.rust_buffer = 11'})
vim.cmd.source()
equal('Lua filetype buffer', vim.g.rust_buffer, 11)
buffer('', 'buffer.lua', {'vim.g.rust_buffer = 12'})
vim.cmd.source()
equal('Lua filename buffer', vim.g.rust_buffer, 12)
buffer('', nil, {'vim.g.rust_buffer = 13'})
vim.cmd('1lua')
equal('explicit Lua range', vim.g.rust_buffer, 13)
local util = require('vim._core.util')
local original = util.source_is_lua
local detected = {}
util.source_is_lua = function(buf, first, last)
  detected = {buf == api.nvim_get_current_buf(), first, last}
  return true
end
buffer('', nil, {'invalid', 'vim.g.rust_buffer = 14'})
vim.cmd('2source')
util.source_is_lua = original
equal('injected range', detected, {true, 2, 2})
equal('injected Lua execution', vim.g.rust_buffer, 14)

local profile = root .. '/profile.log'
vim.cmd('profile start ' .. fn.fnameescape(profile))
vim.cmd('profile file ' .. fn.fnameescape(parent))
vim.cmd('profile file ' .. fn.fnameescape(child))
source(parent)
source(parent)
vim.cmd('profile stop')
local report = table.concat(fn.readfile(profile), '\n')
equal('nested scripts profiled', report:find('parent.vim', 1, true) ~= nil and
  report:find('child.vim', 1, true) ~= nil, true)
local _, count = report:gsub('Sourced 2 times', '')
equal('profile source counts', count, 2)

fn.delete(root, 'rf')
fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
