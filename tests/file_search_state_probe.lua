local ffi = require('ffi')
ffi.cdef[[
typedef struct { char *data; size_t size; } SearchString;
typedef struct Stack Stack;
struct Stack { Stack *prev; SearchString fixed, wild; char **names; int count, index, stage, level, empty_star; };
typedef struct Seen Seen;
struct Seen { Seen *next; char *wild; bool valid; uint64_t inode, device; char name[0]; };
typedef struct Lists Lists;
struct Lists { Lists *next; char *name; Seen *visited; };
typedef struct {
  Stack *stack; Lists *files, *dirs, *file_lists, *dir_lists;
  SearchString file, start, fixed, wild; int level; SearchString *stops; int what, tag;
} Search;
Search *vim_findfile_init(char *, char *, size_t, char *, int, int, int, Search *, int, char *);
char *vim_findfile(Search *);
void vim_findfile_cleanup(Search *);
char *vim_findfile_stopdir(char *);
void free_findfile(void);
void xfree(void *);
]]
local C, rows = ffi.C, {}
local old, tmp = vim.fn.getcwd(), vim.fn.tempname()
for _, dir in ipairs({ 'one/sub/sub2', 'two/sub', 'semi;dir', 'é/Ω', 'one/dir' }) do
  vim.fn.mkdir(tmp .. '/' .. dir, 'p')
end
vim.api.nvim_set_current_dir(tmp)
for _, name in ipairs({ 'target', 'one/target', 'one/sub/target', 'two/sub/target', 'semi;dir/target',
                        'é/Ω/target', 'one/sub/sub2/target', 'one/other', 'two/target.suf' }) do
  vim.fn.writefile({}, name)
end
assert(vim.uv.fs_link('one/target', 'two/target'))
assert(vim.uv.fs_symlink('one/sub', 'alias', { dir = true }))
local cwd = vim.uv.cwd()
local function text(p, len)
  if p == nil then return false end
  return (ffi.string(p, len):gsub(vim.pesc(cwd), '<cwd>'))
end
local function writable(s) if s ~= nil then return ffi.new('char[?]', #s+1, s) end end
local function lists(p)
  local result = {}
  while p ~= nil do
    local entries, n = {}, p.visited
    while n ~= nil do
      entries[#entries+1] = { n.valid, text(n.wild), text(n.name) }
      n = n.next
    end
    result[#result+1] = { text(p.name), entries }
    p = p.next
  end
  return result
end
local function state(ctx)
  local s, stack = ctx.stack, {}
  while s ~= nil do
    stack[#stack+1] = { text(s.fixed.data, s.fixed.size), text(s.wild.data, s.wild.size),
                         s.count, s.index, s.stage, s.level, s.empty_star }
    s = s.prev
  end
  return { stack, lists(ctx.file_lists), lists(ctx.dir_lists), ctx.level, ctx.what, ctx.tag }
end
for _, src in ipairs({ '', ';', ';;', 'abc', 'abc;', 'abc;x', [[a\;b;c]], [[\;]], [[a\\;x;y]],
                       'one;two;three', [[a\;b\;c]], [[a\;b;;]], '한글;é' }) do
  local buf = writable(src)
  local p = ffi.cast('char *', buf)
  local pieces = {}
  repeat
    local nextp = C.vim_findfile_stopdir(p)
    pieces[#pieces+1] = { text(p), nextp ~= nil and tonumber(nextp-ffi.cast('char *',buf)) or false }
    p = nextp
  until p == nil
  rows[#rows+1] = { 'stop', src, pieces, text(buf, #src+1) }
end
C.vim_findfile_cleanup(nil)
vim.bo.suffixesadd = '.suf'
for _, ic in ipairs({ false, true }) do
  vim.o.fileignorecase = ic
  for _, level in ipairs({ 1, 4, 30 }) do
    local ctx
    for i, case in ipairs({ {'**', 'target', 0}, {'**2', 'target', 0}, {'one/**1', 'target', 0},
                             {'**', 'other', 0}, {'é/Ω', 'target', 0}, {'one/*', 'dir', 1},
                             {'**', 'TARGET', 2}, {'http://invalid.test', 'file', 2},
                             {'http://invalid.test', 'file', 2}, {'two', 'target', 0}, {'alias', 'target', 0} }) do
      local dir, name, what = unpack(case)
      local search = C.vim_findfile_init(writable(dir), writable(name), #name, nil, level, 0, what,
                                         ctx, 0, nil)
      assert(search ~= nil)
      ctx = search
      rows[#rows+1] = { 'begin', ic, level, i, state(ctx) }
      for step = 1, 32 do
        local p = C.vim_findfile(ctx)
        rows[#rows+1] = { 'step', i, step, text(p), state(ctx) }
        if p == nil then break end
        C.xfree(p)
        if i == 1 and step == 2 then break end -- reinitialize with a partially consumed stack
      end
    end
    C.vim_findfile_cleanup(ctx)
  end
end
if pcall(function() return C.free_findfile end) then
  C.free_findfile()
  C.free_findfile()
  local p = C.vim_findfile_init(writable('one'), writable('other'), 5, nil, 4, 0, 0, nil, 0, nil)
  assert(p ~= nil)
  local found = C.vim_findfile(p)
  assert(found ~= nil and ffi.string(found) == 'one/other')
  C.xfree(found)
  C.vim_findfile_cleanup(p)
  C.free_findfile()
end
vim.api.nvim_set_current_dir(old)
vim.fn.delete(tmp, 'rf')
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
