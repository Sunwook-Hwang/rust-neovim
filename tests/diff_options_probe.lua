local ffi = require('ffi')
ffi.cdef[[
extern int diff_context, diff_foldcolumn;
bool diffopt_horizontal(void);
bool diffopt_hiddenoff(void);
bool diffopt_closeoff(void);
bool diffopt_filler(void);
int diff_internal(void);
]]
local rows = {}
local function record(value)
  local ok, err = pcall(function() vim.o.diffopt = value end)
  rows[#rows + 1] = { value, ok, ok and '' or tostring(err):match('E%d+') or 'error', vim.o.diffopt,
    ffi.C.diff_context, ffi.C.diff_foldcolumn, ffi.C.diffopt_horizontal(), ffi.C.diffopt_hiddenoff(),
    ffi.C.diffopt_closeoff(), ffi.C.diffopt_filler(), ffi.C.diff_internal() }
end
for _, value in ipairs({
  '', ',', ',,', 'filler,,internal,', 'vertical', 'horizontal', 'horizontal,vertical',
  'hiddenoff,closeoff,internal', 'internal,followwrap,anchor', 'linematch:0', 'linematch:60',
  'context:0,foldcolumn:0', 'context:10,context:2147483648', 'foldcolumn:7,foldcolumn:999999999999999999999999',
  'context:00000001', 'context:-1', 'foldcolumn:+3', 'linematch:', 'context:1x', 'internalx',
  'inline:none,inline:char', 'inline:word,inline:simple', 'inline:', 'inline:other',
  'indent-heuristic,algorithm:patience,algorithm:myers', 'algorithm:histogram,indent-heuristic',
  'algorithm:', 'algorithm:other', 'FILLER', ' icase', 'icase,iblank,iwhite,iwhiteall,iwhiteeol',
}) do record(value) end
vim.o.diffopt = 'internal'
vim.o.diffexpr = 'ExternalProbe()'
record('internal')
vim.o.diffexpr = ''
record('internal')
local api = vim.api
local function pair()
  api.nvim_buf_set_lines(0,0,-1,false,{'head','same','mid','tail'})
  vim.cmd.diffthis()
  vim.cmd.vnew()
  api.nvim_buf_set_lines(0,0,-1,false,{'HEAD',' same','mid','added','tail'})
  vim.cmd.diffthis()
  return api.nvim_get_current_win()
end
local wins = {pair()}
vim.cmd.tabnew()
wins[2] = pair()
for _, opt in ipairs({
  'internal,filler', 'internal,linematch:30,icase,iwhiteall', 'internal,algorithm:minimal,inline:char',
  'internal,algorithm:histogram,indent-heuristic', 'internal,context:0,inline:word', 'internal,inline:none',
  'internal,algorithm:invalid', 'internal,filler,context:2',
}) do
  record(opt)
  for i, win in ipairs(wins) do
    api.nvim_set_current_win(win)
    for line = 1, 6 do
      rows[#rows + 1] = { i, line, vim.fn.diff_filler(line),
        vim.fn.synIDattr(vim.fn.diff_hlID(line, 1), 'name'), vim.fn.foldlevel(line) }
    end
  end
end
vim.fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
