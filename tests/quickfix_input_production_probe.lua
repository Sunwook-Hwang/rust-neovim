local rows={}
vim.o.efm='%f:%l:%m'
local inputs={'','demo.c:1:one','demo.c:1:one\n目录.c:2:UTF组合é\n','\239\187\191demo.c:1:bom\r\ndemo.c:2:two\r\n',string.rep('a',1023)..'\nshort',string.rep('b',1024)..'\nshort',string.rep('c',4095)..'\nlast',string.rep('d',4096)..'\nlast',string.rep('e',4097)..'\nlast',string.rep('f',12000)..'\ndemo.c:2:short\n'}
for _,source in ipairs({'string','list','buffer','file'})do
 for variant,text in ipairs(inputs)do
  for _,encoding in ipairs({'utf-8','latin1'})do
   vim.v.errmsg=''
   local command
   local lines=vim.split(text,'\n',{plain=true})
   if source=='string' then vim.g.qf_input=text;command='silent cexpr g:qf_input'
   elseif source=='list' then vim.g.qf_input=lines;command='silent cexpr g:qf_input'
   elseif source=='buffer' then vim.api.nvim_buf_set_lines(0,0,-1,false,lines);command='silent cbuffer'
   else local f=assert(io.open('errors.txt','wb'));f:write(text);f:close();vim.o.makeencoding=encoding;command='silent cfile errors.txt' end
   local ok,error=pcall(vim.cmd,command)
   rows[#rows+1]={source,variant,encoding,ok,ok and '' or tostring(error),vim.v.errmsg,vim.fn.getqflist({items=1,idx=1})}
  end
 end
end
os.remove('errors.txt');local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
