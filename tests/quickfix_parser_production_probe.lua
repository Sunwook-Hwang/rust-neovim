local rows={}
vim.api.nvim_buf_set_lines(0,0,-1,false,{'one','two','three'})
local formats={
 '%f:%l:%c:%m','%f:%l-%e:%c-%k:%m','%b:%l:%m','%n:%m','%t:%f:%l:%m','%f:%v:%m','%o:%f:%l:%m','%f:%s:%m',
 '%A%f:%l:%m,%C%p^,%Z%t','%+G%.%#','%-Gignore %.%#,%f:%l:%m','%f\\,%l\\,%m',
 '%Ddir %f,%Xleave %f,%f:%l:%m','%P[%f],%Qdone %f,%f:%l:%m','%f:%l:%m,%>ignore %m',
 '','%q','%f:%f:%m','%D%l','%r','%*x','%*[abc','%f:%l:%','%f:%l:%*\\d:%m',
}
local sources={
 {},{'demo.c:2:7:message','invalid','目录.c:3:9:Unicode'},
 {'demo.c:2-3:4-9:range','1:2:buffer','42:error','-7:negative','2147483647:maximum','2147483648:overflow','999999999999999999999999999:large'},
 {'E:demo.c:2:message','demo.c:17:virtual','mod:demo.c:1:module','demo.c:search.*text:pattern'},
 {'demo.c:1:begin','  \t ^','E','ignore something','demo.c,2,message','dir .','demo.c:2:directory','leave .'},
 {'[demo.c]','demo.c:1:entry','done demo.c','$REOVIM_QF_FILE:1:environment'},
 {string.rep('x',4096)..':2:7:long','demo.c:1:UTF组合é'},
}
for _,format in ipairs(formats)do for variant,lines in ipairs(sources)do
 vim.v.errmsg=''
 local ok,result=pcall(vim.fn.getqflist,{lines=lines,efm=format})
 rows[#rows+1]={format,variant,ok,result,vim.v.errmsg}
end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
