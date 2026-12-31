local ffi = require('ffi')
ffi.cdef[[
void do_autocmd_dirchanged(char *, int, int, bool);
int vim_chdirfile(char *, int);
int vim_chdir(char *);
extern char NameBuff[];
extern int emsg_silent;
]]
local C, rows = ffi.C, {}
local old, temp = vim.uv.cwd(), vim.fn.tempname()
for _, d in ipairs({ 'one/sub', 'two', 'one/target' }) do vim.fn.mkdir(temp .. '/' .. d, 'p') end
assert(vim.uv.chdir(temp))
local cwd = vim.uv.cwd()
local function norm(s) return (s:gsub(vim.pesc(cwd),'<cwd>')) end
local function buf(s) return ffi.new('char[?]', #s+1,s) end
local log = {}
local group = vim.api.nvim_create_augroup('FileSearchCdProbe', {})
local function record(args)
  local event = vim.deepcopy(vim.v.event)
  if event.directory then event.directory = norm(event.directory) end
  if event.cwd then event.cwd = norm(event.cwd) end
  local changed = pcall(vim.cmd, 'let v:event.scope = "overwritten"')
  log[#log+1] = { args.event, norm(args.match), norm(args.file), event, changed, norm(vim.uv.cwd()) }
  if #log < 4 then C.do_autocmd_dirchanged(buf('nested'), 0, 0, not (args.event=='DirChangedPre')) end
end
local events = { 'DirChangedPre', 'DirChanged' }
local function capture(tag, parameters, result)
  rows[#rows+1] = { tag, parameters, result, norm(vim.uv.cwd()), log, vim.deepcopy(vim.v.event) }
  log = {}
end
for _, registered in ipairs({ 0, 1, 2, 3 }) do
  vim.api.nvim_clear_autocmds({ group=group })
  for i, event in ipairs(events) do
    if bit.band(registered, bit.lshift(1,i-1)) ~= 0 then
      vim.api.nvim_create_autocmd(event,{ group=group, callback=record })
    end
  end
  for scope=0,2 do
    for cause=0,2 do
      for _, pre in ipairs({ false, true }) do
        C.do_autocmd_dirchanged(buf(cwd..'/two'),scope,cause,pre)
        capture('event',{registered,scope,cause,pre},true)
      end
    end
  end
  for _, file in ipairs({ cwd..'/one/file', cwd..'/file', cwd..'/absent/file', 'one/sub/file', 'file' }) do
    for cause=-1,2 do
      assert(vim.uv.chdir(cwd))
      local ok = C.vim_chdirfile(buf(file),cause)
      capture('file',{registered,norm(file),cause},{ok,norm(ffi.string(C.NameBuff))})
    end
  end
end
vim.api.nvim_clear_autocmds({group=group})
vim.o.cdpath = 'one,two,'
C.emsg_silent = C.emsg_silent+1
for _, dir in ipairs({ 'target','sub','one','two','./two','../no-such-directory',cwd..'/one' }) do
  assert(vim.uv.chdir(cwd))
  vim.v.errmsg = ''
  local ok=C.vim_chdir(buf(dir))
  capture('cd',norm(dir),{ok,norm(vim.v.errmsg)})
end
C.emsg_silent=C.emsg_silent-1
assert(vim.uv.chdir(old))
vim.fn.delete(temp,'rf')
vim.fn.writefile({ vim.json.encode(rows) },assert(vim.env.REOVIM_REPORT))
