local rows={}
local function snapshot(label,err)
 local q=vim.fn.getqflist({all=1});local l=vim.fn.getloclist(0,{all=1})
 local function clean(v)
  v.id=nil;v.winid=nil;v.qfbufnr=nil;v.filewinid=nil
  for _,i in ipairs(v.items or {})do if i.bufnr~=0 then i.file=vim.fn.fnamemodify(vim.fn.bufname(i.bufnr),':t')end;i.bufnr=nil end
  return v
 end
 rows[#rows+1]={label=label,error=err or '',global=clean(q),location=clean(l),cpo=vim.o.cpo,help=vim.bo.buftype=='help',line=vim.fn.line('.'),name=vim.fn.fnamemodify(vim.fn.bufname('%'),':t'),events=vim.deepcopy(_G.events)}
end
vim.o.rtp=vim.env.REOVIM_HELP_RTP
vim.o.hidden=true
vim.o.cpo='aABceFs'
_G.events={}
vim.cmd([[
augroup TestHelp
 autocmd!
 autocmd QuickFixCmdPre * lua table.insert(events,'pre:'..vim.fn.expand('<amatch>'))
 autocmd QuickFixCmdPost * lua table.insert(events,'post:'..vim.fn.expand('<amatch>'))
augroup END
]])
for _,cmd in ipairs({'helpgrep NEEDLE','helpgrep NEEDLE@en','helpgrep NEEDLE@ja','helpgrep NEEDLE@EN','helpgrep NEEDLE@fr','helpgrep NO_MATCH_AT_ALL','helpgrep [','helpgrep \\(','lhelpgrep NEEDLE','lhelpgrep NEEDLE@ja','lhelpgrep NO_MATCH_AT_ALL'})do
 local ok,e=pcall(vim.cmd,cmd);snapshot(cmd,ok and '' or tostring(e))
end
-- A visible help window can own a pre-existing location list.
vim.cmd('helpgrep NEEDLE')
vim.fn.setloclist(0,{},' ',{title='existing',items={{filename='seed.txt',lnum=1,text='seed'}}})
local ok,e=pcall(vim.cmd,'lhelpgrep NEEDLE@en');snapshot('existing location',ok and '' or tostring(e))
for _,change in ipairs({"vim.o.cpo='a'","vim.o.cpo=''","vim.fn.setqflist({},'r',{title='post replaced',items={}})","vim.fn.setloclist(0,{},'f')"})do
 vim.cmd('autocmd TestHelp QuickFixCmdPost * lua '..change)
 for _,cmd in ipairs({'helpgrep NEEDLE','lhelpgrep NEEDLE'})do
  ok,e=pcall(vim.cmd,cmd);snapshot(change..':'..cmd,ok and '' or tostring(e))
 end
 vim.cmd('autocmd! TestHelp QuickFixCmdPost')
end
vim.cmd('autocmd TestHelp QuickFixCmdPre * throw "help-pre-stop"')
ok,e=pcall(vim.cmd,'helpgrep NEEDLE');snapshot('pre abort',ok and '' or tostring(e))
vim.cmd('autocmd! TestHelp')
-- Multi-file/language and bounded fgets record boundaries, with both regex engines.
for _,engine in ipairs({1,2})do
 vim.o.regexpengine=engine
 for _,pattern in ipairs({'NEEDLE','界','é','^NEEDLE','TAIL','long','\\%1l','.'})do
  for _,cmd in ipairs({'helpgrep','lhelpgrep'})do
   ok,e=pcall(vim.cmd,cmd..' '..pattern);snapshot(engine..':'..cmd..':'..pattern,ok and '' or tostring(e))
  end
 end
end
vim.o.rtp=vim.env.REOVIM_HELP_RTP..'/missing'
for _,cmd in ipairs({'helpgrep NEEDLE','lhelpgrep NEEDLE'})do
 ok,e=pcall(vim.cmd,cmd);snapshot('empty runtime:'..cmd,ok and '' or tostring(e))
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
