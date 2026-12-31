-- Native user-command replacement contracts, with an isolated temporary buffer.
vim.api.nvim_buf_set_lines(0,0,-1,false,{'one','two','three','four','five','six'})
vim.cmd([=[command! -bang -range -register -nargs=* RustExpand let g:rust_expand = [<q-args>, [<f-args>], '<bang>', <line1>, <line2>, <count>, <range>, <q-mods>, '<reg>', '<lt>', '<unknown>']]=])
local rows={}
for _,arg in ipairs({'','one','one two','  one  two  ','one\ttwo','one\\ two three','one\\\\ two','one\\\ttwo','unicode 中 é','trailing\\','escape\\ ','quote"','لَا','👩‍💻'})do
 for _,bang in ipairs({'','!'})do
  local code='RustExpand'..bang..' '..arg
  local ok,err=pcall(vim.cmd,code)
  rows[#rows+1]={code,ok,ok and vim.g.rust_expand or tostring(err)}
 end
end
for _,code in ipairs({'2,3RustExpand one two','silent! vertical botright 5verbose RustExpand a one two','RustExpand a one\\ two'})do
 local ok,err=pcall(vim.cmd,code);rows[#rows+1]={code,ok,ok and vim.g.rust_expand or tostring(err)}
end
for _,args in ipairs({{}, {'one space','é','\\quote"'}, {'中','👩‍💻'}})do
 local ok,err=pcall(vim.api.nvim_cmd,{cmd='RustExpand',args=args},{})
 rows[#rows+1]={'explicit args',args,ok,ok and vim.g.rust_expand or tostring(err)}
end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close()
vim.cmd('qa!')
