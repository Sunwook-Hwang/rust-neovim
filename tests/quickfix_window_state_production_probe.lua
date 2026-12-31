local rows={};local base=vim.api.nvim_get_current_buf();vim.api.nvim_buf_set_name(base,'demo.c')
local function record(label,parent)
 rows[#rows+1]={label,vim.fn.getqflist({all=1}),vim.fn.getloclist(parent,{all=1}),vim.api.nvim_win_get_cursor(0),vim.api.nvim_win_get_option(parent,'lhistory'),vim.wo.lhistory}
end
for variant=1,8 do
 vim.api.nvim_set_current_buf(base);vim.api.nvim_buf_set_lines(base,0,-1,false,{'one','two','three','four','five','six'})
 local parent=vim.api.nvim_get_current_win();vim.wo.lhistory=4
 for i=1,3 do
  local what={items={{bufnr=base,lnum=2,col=1,text='first'},{bufnr=base,lnum=5,text='last'}},title='history '..i,idx=variant%2+1}
  assert(vim.fn.setqflist({},' ',what)==0);assert(vim.fn.setloclist(0,{},' ',what)==0)
 end
 record('initial',parent)
 vim.cmd('lopen');record('reference',parent)
 for _,n in ipairs({1,5,3})do vim.wo.lhistory=n;record('reference resize '..n,parent)end
 vim.cmd('lclose');for _,n in ipairs({5,2,4})do vim.wo.lhistory=n;record('parent resize '..n,parent)end
 vim.cmd('copen');vim.cmd('2cc');record('quickfix current jump',parent);vim.cmd('cclose')
 vim.api.nvim_set_current_win(parent);vim.api.nvim_buf_set_lines(base,1,1,false,{'inserted','inserted two'});record('insert adjusted',parent)
 vim.api.nvim_buf_set_lines(base,3,4,false,{});record('deleted adjusted',parent)
 vim.cmd('lopen');vim.cmd('1ll');record('location current jump',parent);vim.cmd('lclose')
 vim.cmd('tab split');vim.cmd('copen');record('other tab open',vim.api.nvim_get_current_win());vim.cmd('cclose');vim.cmd('tabclose')
 vim.cmd('copen');record('reopened buffer',parent);vim.cmd('cclose')
 vim.fn.setloclist(0,{},'f');vim.fn.setqflist({},'f')
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
