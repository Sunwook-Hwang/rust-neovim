local rows={}
vim.o.hidden=false;vim.o.swapfile=false;vim.o.modelines=5
local function snapshot(label,error)
 local q=vim.fn.getqflist({all=1});local l=vim.fn.getloclist(0,{all=1})
 for _,v in ipairs({q,l})do v.id=nil;v.winid=nil;v.qfbufnr=nil;v.filewinid=nil
  for _,i in ipairs(v.items or {})do i.file=i.bufnr~=0 and vim.fn.fnamemodify(vim.fn.bufname(i.bufnr),':t') or '';i.bufnr=nil end
 end
 local buffers={};for _,b in ipairs(vim.fn.getbufinfo())do buffers[#buffers+1]={name=vim.fn.fnamemodify(b.name,':t'),loaded=b.loaded,listed=b.listed,hidden=b.hidden,linecount=b.linecount,windows=#b.windows,changed=b.changed}end
 rows[#rows+1]={label=label,error=error or '',errmsg=vim.v.errmsg,global=q,location=l,cwd=vim.fn.getcwd(),localdir=vim.fn.haslocaldir(),buffers=buffers,name=vim.fn.fnamemodify(vim.fn.bufname('%'),':t'),line=vim.fn.line('.'),modelines=vim.o.modelines,eventignore=vim.o.eventignore,windows=#vim.api.nvim_list_wins()}
end
local f=require('ffi');f.cdef[[void reovim_qf_vgr_fixture(int,int,const char *,int,int);]]
local library=f.load(vim.env.REOVIM_VGR_LIBRARY);_G.vgr_fixture_library=library
local mode=tonumber(vim.env.REOVIM_VGR_MODE)
local slots={vimgrep=0,lvimgrep=1,vimgrepadd=2,lvimgrepadd=3,grep=4,lgrep=5,grepadd=6,lgrepadd=7}
local function call(cmd)
 local count,name,force,arg=cmd:match('^(%d*)(%a+)(!?)(.*)$')
 local slot=slots[name]
 if slot then library.reovim_qf_vgr_fixture(mode,slot,arg:match('^%s*(.*)$'),count=='' and -1 or tonumber(count),force=='' and 0 or 1)
 else vim.cmd(cmd) end
end
jit.off(call,true)
local function run(cmd,label) vim.v.errmsg='';local ok,e=pcall(call,cmd);snapshot(label or cmd,ok and '' or tostring(e))end
run('vimgrep //j one.txt','no previous pattern')
-- Unloaded, loaded, duplicate-name and retained-first-match lifetime paths.
for _,hidden in ipairs({false,true})do
 vim.o.hidden=hidden
 for _,cmd in ipairs({'vimgrep /NEEDLE/j one.txt two.txt','vimgrep /NEEDLE/g one.txt two.txt','vimgrepadd /TAIL/j one.txt','lvimgrep /NEEDLE/j one.txt two.txt','lvimgrep /MISSING/j no.txt','vimgrep /MISSING/j two.txt','vimgrep /NEEDLE/j no.txt one.txt','vimgrep /NEEDLE/ one.txt','1vimgrep /NEEDLE/g one.txt two.txt'})do run(cmd,tostring(hidden)..':'..cmd)end
end
-- Both regex engines, zero-width/multiline/global/fuzzy patterns and append/count/force.
for _,engine in ipairs({1,2})do
 vim.o.regexpengine=engine
 for _,pattern in ipairs({'NEEDLE','^','\\<','NEEDLE\\nTAIL','界','é','MISSING','\\('})do
  for _,cmd in ipairs({'vimgrep','vimgrepadd','lvimgrep','lvimgrepadd'})do
   run(cmd..' /'..pattern..'/gj one.txt two.txt',engine..':'..cmd..':'..pattern)
  end
 end
end
for _,pattern in ipairs({'NL','NEEDLE','界e','é','one','MISSING'})do
 for _,flags in ipairs({'fj','fgj'})do run('vimgrep /'..pattern..'/'..flags..' one.txt two.txt','fuzzy:'..pattern..':'..flags)end
end
for _,cmd in ipairs({'vimgrep //j one.txt','vimgrep /NEEDLE/','vimgrep /NEEDLE/j','vimgrep /NEEDLE/j *.missing','vimgrep! /NEEDLE/ one.txt'})do run(cmd)end
vim.o.grepprg='internal';run('grep NEEDLE one.txt two.txt','internal grep');run('lgrepadd NEEDLE one.txt','internal location append')
-- Existing unloaded buffer with the same filename must survive dummy searches.
vim.cmd('badd duplicate.txt');run('vimgrep /NEEDLE/j duplicate.txt','duplicate unloaded')
vim.cmd('edit loaded.txt');run('vimgrep /NEEDLE/j loaded.txt','existing loaded')
-- Read/autochdir hooks and option restoration.
vim.cmd([[autocmd BufReadPost changed.txt lcd sub]])
run('vimgrep /NEEDLE/j changed.txt','read lcd nojump')
run('vimgrep /NEEDLE/ changed.txt','read lcd jump')
vim.cmd('autocmd! BufReadPost');vim.cmd('cd '..vim.env.REOVIM_DUMMY_ROOT)
vim.cmd('autocmd BufReadPost switches.txt edit replacement.txt')
run('vimgrep /NEEDLE/j switches.txt','read switches current buffer')
vim.cmd('autocmd! BufReadPost')
-- Dummy windows that cannot all be closed retain a real buffer instead of stale dummy state.
vim.cmd('autocmd BufReadPost windows.txt split')
run('vimgrep /MISSING/j windows.txt','read opens window nomatch')
vim.cmd('autocmd! BufReadPost')
run('only!','close read windows')
-- Cleanup of hidden quickfix buffers and location stacks during window/tab teardown.
for _,cmd in ipairs({'setqflist','setloclist'})do
 for pass=1,3 do
  if cmd=='setqflist' then vim.fn.setqflist({},' ',{items={{filename='one.txt',lnum=1,text='entry'}}});run('copen','qf open '..pass);run('cclose','qf hide '..pass);vim.fn.setqflist({},'f');snapshot('qf stack free '..pass)
  else vim.cmd('split');vim.fn.setloclist(0,{},' ',{items={{filename='one.txt',lnum=1,text='entry'}}});run('lopen','loc open '..pass);run('lclose','loc hide '..pass);run('close!','loc owner close '..pass)end
 end
end
vim.cmd('tabnew');vim.fn.setloclist(0,{},' ',{items={{filename='one.txt',lnum=1,text='entry'}}});run('lopen','tab loc open');run('tabclose!','tab loc teardown')
-- List mutation in read/post callbacks must preserve or reject the original saved id.
for _,change in ipairs({"vim.fn.setqflist({},' ',{items={}})","vim.fn.setqflist({},'f')","vim.fn.setloclist(0,{},'f')"})do
 vim.cmd('autocmd QuickFixCmdPost * lua '..change)
 run('vimgrep /NEEDLE/j one.txt','post global:'..change);run('lvimgrep /NEEDLE/j one.txt','post location:'..change)
 vim.cmd('autocmd! QuickFixCmdPost')
end
vim.cmd('autocmd QuickFixCmdPre * throw "vgr-pre-stop"');run('vimgrep /NEEDLE/j one.txt','pre abort');vim.cmd('autocmd! QuickFixCmdPre')
-- Read and FileType callbacks can replace/free the list before parent resume.
for _,event in ipairs({'BufReadPost','FileType'})do
 for _,change in ipairs({"vim.fn.setqflist({},' ',{items={}})","vim.fn.setqflist({},'f')","vim.fn.setloclist(0,{},'f')"})do
  vim.cmd('autocmd '..event..' * lua '..change)
  run('vimgrep /NEEDLE/j changed.txt',event..':global:'..change)
  run('lvimgrep /NEEDLE/j changed.txt',event..':location:'..change)
  vim.cmd('autocmd! '..event)
 end
end
-- Search after teardown confirms references remain usable.
run('vimgrep /NEEDLE/j one.txt two.txt','final search')
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
