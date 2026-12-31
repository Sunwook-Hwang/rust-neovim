local ffi = require('ffi')
ffi.cdef[[
char **shell_build_argv(const char *, const char *);
void shell_free_argv(char **);
char *shell_argv_to_str(char *const *);
void xfree(void *);
]]
local C, rows = ffi.C, {}
C.shell_free_argv(nil)
for _, shell in ipairs({ '/bin/sh', '  word  second', 'a" b" c', '"a\tb" "c\\\\"', 'シェル -λ' }) do
  vim.o.shell = shell
  for _, flag in ipairs({ '-c', '-x -o "sh word split" "-"c', '', 'a\tb\nZ' }) do
    vim.o.shellcmdflag = flag
    for _, quote in ipairs({ '', '(', '"(', '"', '[]' }) do
      vim.o.shellxquote = quote
      vim.o.shellxescape = '&|<>()@^'
      for _, args in ipairs({ { false, false }, { '', '' }, { 'echo λ&|^', 'x y' } }) do
        local v = C.shell_build_argv(args[1] or nil, args[2] or nil)
        local words = {}
        for i = 0, 100 do
          if v[i] == nil then break end
          words[#words + 1] = ffi.string(v[i])
        end
        local joined = C.shell_argv_to_str(v)
        rows[#rows + 1] = { words, ffi.string(joined) }
        C.xfree(joined)
        C.shell_free_argv(v)
      end
    end
  end
end
for _, size in ipairs({ 0, 1, 247, 248, 249, 250, 251, 252, 253, 254, 255, 256, 512 }) do
  local word = ('X'):rep(size)
  for _, args in ipairs({ {}, {word}, {'A',word}, {word,'B'} }) do
    local v = ffi.new('const char *[?]', #args + 1)
    for i, arg in ipairs(args) do v[i - 1] = arg end
    local text = C.shell_argv_to_str(ffi.cast('char **', v))
    rows[#rows + 1] = { size, #args, ffi.string(text) }
    C.xfree(text)
  end
end
vim.fn.writefile({ vim.json.encode(rows) }, assert(vim.env.REOVIM_REPORT))
