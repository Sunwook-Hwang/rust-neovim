local ffi = require('ffi')
ffi.cdef[[
char *get_mess_lang(void);
char *get_locales(void *, int);
char *get_lang_arg(void *, int);
void set_lang_var(void);
void init_locale(void);
void lang_init(void);
void free_locales(void);
]]
local C, rows = ffi.C, {}
local report = vim.env.REOVIM_REPORT
local function record(...) rows[#rows + 1] = { ... } end
local function borrowed(p) if p == nil then return false end return ffi.string(p) end
local function info()
  return { vim.v.ctype, vim.v.lang, vim.v.lc_time, vim.v.collate, vim.o.helplang, borrowed(C.get_mess_lang()),
    vim.env.LANG or false, vim.env.LANGUAGE or false, vim.env.LC_MESSAGES or false }
end
if vim.env.REOVIM_TEST_LOCALE_SHELL then vim.o.shell = vim.env.REOVIM_TEST_LOCALE_SHELL end
local names = {}
for i = 0, 65536 do
  local locale = borrowed(C.get_locales(nil, i))
  if locale == false then break end
  assert(borrowed(C.get_lang_arg(nil, i + 4)) == locale)
  names[#names + 1] = locale
end
record('enumerated', #names, vim.fn.sha256(table.concat(names, '\n')))
for i = 0, 3 do record('category', i, borrowed(C.get_lang_arg(nil, i))) end
for _, lang in ipairs({ 'C', 'POSIX', 'en_US.UTF-8', 'bogus_REOVIM_LOCALE' }) do
  for _, cat in ipairs({ '', 'mes ', 'CTYPE ', 'tim ', 'col ', 'messages ', 'collate ' }) do
    local ok, value = pcall(vim.api.nvim_exec2, 'language ' .. cat .. lang, { output = true })
    record('set', cat, lang, ok, ok and value.output or tostring(value), info())
  end
end
for _, cat in ipairs({ '', 'mess', 'messages', 'CTY', 'time', 'collate', 'me', 'ti',
    'messagesX', 'MESSAGESwrong', 'ctype\t', 'nonexistent' }) do
  local ok, value = pcall(vim.api.nvim_exec2, 'language ' .. cat, { output = true })
  record('query', cat, ok, ok and value.output or tostring(value))
end
for _, prefix in ipairs({ 'm', 'mes', 'C', 'ct', 'time ', 'collate ', 'invalid-z' }) do
  local result = vim.fn.getcompletion('language ' .. prefix, 'cmdline')
  record('completion', prefix, #result, vim.fn.sha256(table.concat(result, '\n')))
end
for _, value in ipairs({ false, '', 'C', 'POSIX', 'bogus_REOVIM_LOCALE' }) do
  vim.env.LANG = value or nil
  C.lang_init()
  C.init_locale()
  C.set_lang_var()
  record('initialize', value, info())
end
if pcall(function() return C.free_locales end) then
  C.free_locales()
  record('EXITFREE', C.get_locales(nil, 0) == nil, C.get_lang_arg(nil, 4) == nil)
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(report))
