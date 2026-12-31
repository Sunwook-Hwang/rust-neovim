local rows={}
vim.cmd([[function! QfControlFixture(info)
 return []
endfunction]])
local function record(label)
 rows[#rows+1]={label,vim.fn.getloclist(0,{items=1,idx=1,nr=1,size=1,title=1,context=1,quickfixtextfunc=1})}
end
for variant=1,8 do
 vim.wo.lhistory=3
 for index=1,3 do
  local items=variant%3==0 and {} or {{bufnr=vim.api.nvim_get_current_buf(),lnum=1,col=index,text='first',valid=0,user_data={variant,index,{unicode='目录'}}},{bufnr=vim.api.nvim_get_current_buf(),lnum=2,text='second',type='W',user_data='payload'}}
  assert(vim.fn.setloclist(0,{},' ',{items=items,title='loc '..index,context={index,variant,{nested=true}},quickfixtextfunc='QfControlFixture',idx=variant%2+1})==0)
  record('source '..variant..':'..index)
 end
 vim.cmd('silent lolder');record('source older '..variant)
 vim.cmd('split');record('child '..variant)
 assert(vim.fn.setloclist(0,{},'a',{items={{text='child only',valid=0,user_data={child=true}}},context={child=variant}})==0)
 record('child append '..variant)
 vim.cmd('close');record('source unchanged '..variant)
 if variant%3~=0 then
  vim.cmd('lopen');record('reference '..variant)
  vim.cmd('split');record('reference copy '..variant)
  vim.cmd('close');vim.cmd('lclose');record('source after reference '..variant)
 end
 vim.fn.setloclist(0,{},'f')
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
