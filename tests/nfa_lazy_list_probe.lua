vim.o.regexpengine=2
local patterns={
 [[^\%(def\|class\|async\s\+def\)\s\+\h\w*\s*[(:]], [[^z]], [[a]],
 [[\(a\)\1]], [[\(a*\)*b]], [[\(a\|aa\)*b]], [[a\@<=b]], [[\%(a\@<=b\)\@<=c]],
 [[\(a\)\(b\)\(c\)\(d\)\(e\)\(f\)\(g\)\(h\)\(i\)]],
 [[\(a\+\)\(b\+\)\(c\+\)\(d\+\)\(e\+\)\(f\+\)\(g\+\)\(h\+\)\(i\+\)]],
 [[\(한글\)\(🙂\)]], [[é\+]], [[\%(a\?\)\{20}b]], [[\(.*\)\1]], [[a\nb]],
}
local texts={'','a','ab','abc','value_600 = 600','abcdefghii',string.rep('a',100)..'b','한글🙂éé','a\nb'}
local report={}
for _,limit in ipairs({1,8,64,1000})do
 vim.o.maxmempattern=limit
 for _,ic in ipairs({false,true})do
  vim.o.ignorecase=ic
  for _,pat in ipairs(patterns)do
   for _,text in ipairs(texts)do
    vim.v.errmsg=''
    local ok,result=pcall(vim.fn.matchlist,text,pat)
    report[#report+1]={limit=limit,ic=ic,pattern=pat,text=text,ok=ok,result=result,error=vim.v.errmsg}
   end
  end
 end
end
vim.fn.writefile({vim.json.encode(report)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
