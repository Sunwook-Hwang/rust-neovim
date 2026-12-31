local temp=vim.fn.tempname()
local root, pack = temp..'/rtp', temp..'/pack'
local reports={}
local function script(base, name, lines)
  local path=base..'/autoload/'..name..'.vim'
  vim.fn.mkdir(vim.fs.dirname(path),'p')
  vim.fn.writefile(lines,path)
end
vim.opt.rtp={root}
vim.opt.packpath={temp}
script(root,'port/nested',{'let g:seen += ["nested"]','function port#nested#read()','return 21','endfunction', 'let g:port#nested#number = 17'})
script(root,'port/outer',{'let g:seen += ["outer"]','function port#outer#read()','return port#nested#read() * 2','endfunction'})
script(pack..'/test/start/one','packonly',{'let g:seen += ["pack"]','function packonly#read()','return 33','endfunction'})
vim.g.seen={}
local function observe(expr)
  local ok,v=pcall(vim.fn.eval,expr)
  reports[#reports+1]={expr,ok,ok and v or (tostring(v):match('E%d+') or 'error'),vim.g.seen}
end
for _,v in ipairs({'port#outer#read()','port#nested#read()','g:port#nested#number','packonly#read()','port#missing#read()','port#missing#read()'}) do observe(v) end
script(root,'port/missing',{'let g:seen += ["late"]','function port#missing#read()','return 24','endfunction'})
observe('port#missing#read()');observe('port#outer#read()');observe('packonly#read()')
assert(reports[1][3]==42 and reports[4][3]==33 and reports[6][2]==false)
vim.fn.delete(temp,'rf');vim.fn.writefile({vim.json.encode(reports)},assert(vim.env.REOVIM_REPORT))
