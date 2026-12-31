local dir = vim.fn.tempname()
vim.fn.mkdir(dir)
local reports = {}
local function record(v) reports[#reports+1]=v end
local function err(f)
  local ok,message=pcall(f)
  return ok and 'ok' or tostring(message):match('E%d+')
end
local add = {}
for i=1,5 do
  local file=dir..'/Case '..i..'.vim'
  vim.fn.writefile({
    'let s:nested = {"items": ['..i..', 9]}',
    'function! s:Test() abort','  return s:nested','endfunction',
    'function! RviScriptInfo'..i..'() abort','  return s:nested','endfunction',
  },file)
  vim.cmd.source(vim.fn.fnameescape(file))
  local row=vim.fn.getscriptinfo({name='Case '..i..'[.]vim$'})[1]
  local id=row.sid
  assert(id>0)
  add[i]=id
  local info=vim.fn.getscriptinfo({sid=id})[1]
  local funcs={}
  for _,n in ipairs(info.functions) do funcs[#funcs+1]=n:gsub('<SNR>%d+_', '<SID>') end
  table.sort(funcs)
  record({info.name==file,info.version,info.autoload,info.variables.nested.items,funcs})
  info.variables.nested.items[1]=999
  record(vim.fn.getscriptinfo({sid=id})[1].variables.nested.items[1])
end
for _,ic in ipairs({false,true}) do
  vim.o.ignorecase=ic
  for _,pat in ipairs({'case [1-5][.]vim$', 'Case [24][.]vim$', 'does not exist!'}) do
    record(#vim.fn.getscriptinfo({name=pat}))
  end
end
for _,arg in ipairs({0,-1,99999999,{},vim.empty_dict()}) do
  record(err(function() vim.fn.getscriptinfo({sid=arg}) end))
end
record(err(function() vim.fn.getscriptinfo('bad') end))
record(err(function() vim.cmd('999999scriptnames') end))
vim.cmd(add[3]..'scriptnames')
record(vim.fn.fnamemodify(vim.api.nvim_buf_get_name(0),':t'))
record(vim.fn.execute('filter /Case [24][.]vim$/ scriptnames'):gsub('[^\n]*/Case ', 'Case '):gsub('^\n',''))
vim.fn.delete(dir,'rf')
vim.fn.writefile({vim.json.encode(reports)},assert(vim.env.REOVIM_REPORT))
