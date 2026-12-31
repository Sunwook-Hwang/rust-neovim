local ffi = require('ffi')
ffi.cdef[[
typedef struct { int len, maxlen, itemsize, growsize; void *data; } ArgArray;
typedef struct { ArgArray entries; int refs, id; } ArgList;
typedef struct { char *name; int number; } ArgEntry;
void alist_init(ArgList *);
void alist_clear(ArgList *);
void alist_add(ArgList *, char *, int);
void alist_set(ArgList *, int, char **, int, int *, int);
void alist_unlink(ArgList *);
char *alist_name(ArgEntry *);
char *get_arglist_name(void *, int);
void ga_grow(ArgArray *, int);
void *xmalloc(size_t);
char *xstrdup(const char *);
extern ArgList global_alist;
extern bool got_int;
]]
local C, rows = ffi.C, {}
local function name(p)
  return p ~= nil and ffi.string(p) or false
end
local function snapshot(label)
  local names = {}
  for i = 0, vim.fn.argc() do
    names[#names + 1] = name(C.get_arglist_name(nil, i))
  end
  rows[#rows + 1] = { label, vim.fn.arglistid(), vim.fn.argidx(), vim.fn.argv(), names }
end
vim.o.hidden = true
vim.cmd('args one two three')
snapshot('global')
vim.cmd('argument 2')
for i, command in ipairs({ '0argadd before', '$argadd after', 'arglocal', 'split',
                           'argadd shared', 'close', 'argglobal', 'arglocal local1 local2',
                           'argglobal', 'argedit replacement', 'file renamed', 'argglobal' }) do
  vim.cmd(command)
  snapshot(i)
end
local recursive
vim.api.nvim_create_autocmd('BufAdd', { once=true, pattern='*trigger', callback=function()
  local ok, error = pcall(vim.cmd, 'argadd nested')
  recursive = { ok, tostring(error):match('E%d+') }
end })
vim.cmd('argadd trigger')
assert(recursive and not recursive[1] and recursive[2])
rows[#rows+1] = recursive
snapshot('reentry')
C.alist_unlink(C.global_alist)
snapshot('global unlink')

local list = ffi.new('ArgList[1]')
C.alist_init(list)
local function contents(label)
  local ga = list[0].entries
  local result = { label, ga.len, ga.maxlen, ga.itemsize, ga.growsize }
  local entries = ffi.cast('ArgEntry *', ga.data)
  for i=0,ga.len-1 do
    result[#result+1] = { name(entries[i].name), entries[i].number, name(C.alist_name(entries+i)) }
  end
  rows[#rows+1] = result
end
contents('initial')
C.ga_grow(list[0].entries, 6)
C.alist_add(list, nil, 0)
for mode=0,2 do C.alist_add(list, C.xstrdup('raw' .. mode), mode) end
contents('append')
local function replace(files, reuse, numbers, n)
  local names = ffi.cast('char **', C.xmalloc(#files * ffi.sizeof('char *')))
  for i, s in ipairs(files) do names[i-1] = C.xstrdup(s) end
  C.alist_set(list, #files, names, reuse, numbers, n)
end
local number = vim.fn.bufadd('former')
replace({ 'renamed-buffer', 'separate', 'last' }, 0, ffi.new('int[1]', number), 1)
contents('one buffer reused')
C.got_int = true
replace({ 'discard1', 'discard2' }, 1, nil, 0)
C.got_int = false
contents('interrupted')
replace({ 'after-interrupt' }, 1, nil, 0)
contents('resumed')
C.alist_clear(list)
contents('cleared')
vim.fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
