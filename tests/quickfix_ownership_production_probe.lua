local rows={}
vim.cmd([[function! QfOwnerFixture(info)
  return []
endfunction]])
local function snapshot(label)
 rows[#rows+1]={label,vim.fn.getqflist({all=1}),vim.fn.getloclist(0,{all=1}),vim.o.chistory,vim.wo.lhistory}
end
vim.o.chistory=3;vim.wo.lhistory=3
for round=1,6 do
 for index=1,5 do
  local items={
   {bufnr=vim.api.nvim_get_current_buf(),lnum=1,col=index,text='error '..index,type='E',user_data={round,index,{unicode='目录'}}},
   {lnum=0,col=0,text='invalid message',valid=0,user_data='payload'},
  }
  assert(vim.fn.setqflist({},' ',{items=items,title='qf '..round..':'..index,quickfixtextfunc='QfOwnerFixture',context={round,index,{'nested'}}})==0)
  assert(vim.fn.setloclist(0,{},' ',{items=items,title='loc '..round..':'..index,quickfixtextfunc='QfOwnerFixture',context={round,index}})==0)
  snapshot('push '..round..':'..index)
 end
 vim.cmd('silent colder');vim.cmd('silent lolder');snapshot('older '..round)
 assert(vim.fn.setqflist({},' ',{title='truncate',items={{text='replacement',valid=0}},context='replaced'})==0)
 assert(vim.fn.setloclist(0,{},' ',{title='truncate-loc',items={},context={replaced=true}})==0)
 snapshot('truncate '..round)
 vim.o.chistory=1;vim.wo.lhistory=1;snapshot('shrink '..round)
 vim.o.chistory=4;vim.wo.lhistory=4;snapshot('grow '..round)
 assert(vim.fn.setqflist({},'a',{items={{text='append',valid=0,user_data={x=round}}},title='append'})==0)
 assert(vim.fn.setloclist(0,{},'r',{items={},title='',context={empty=true}})==0)
 snapshot('replace '..round)
end
vim.fn.setqflist({},'f');vim.fn.setloclist(0,{},'f');snapshot('free')
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
