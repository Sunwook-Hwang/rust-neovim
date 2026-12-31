-- Actual production compile/free, including parser/allocator/host services.
local ffi=require('ffi')
ffi.cdef[[void *vim_regcomp(const char *,int);void vim_regfree(void *);]]
local names={'alnum','alpha','backspace','blank','cntrl','digit','escape','fname','graph','ident','keyword','lower','print','punct','return','space','tab','upper','xdigit'}
local cases={}
for _,name in ipairs(names)do cases[#cases+1]={name,'[[:'..name..':]]'}end
cases[#cases+1]={'plain','value_\\d\\+'}
cases[#cases+1]={'ascii','abc'}
cases[#cases+1]={'unicode','한글🙂é'}
cases[#cases+1]={'alpha8',string.rep('[[:alpha:]]',8)}
cases[#cases+1]={'punct8',string.rep('[[:punct:]]',8)}
cases[#cases+1]={'class19',table.concat((function()local a={}for _,n in ipairs(names)do a[#a+1]='[[:'..n..':]]'end return a end)())}
local rows={};local iterations=tonumber(vim.env.CLASS_ITERATIONS)or 2000
for _,engine in ipairs({1,2})do
 vim.o.regexpengine=engine
 for _,case in ipairs(cases)do
  local initial=ffi.C.vim_regcomp(case[2],3);assert(initial~=nil,case[1]);ffi.C.vim_regfree(initial)
  local count=0;local start=vim.uv.hrtime()
  for _=1,iterations do local p=ffi.C.vim_regcomp(case[2],3);if p~=nil then count=count+1;ffi.C.vim_regfree(p)end end
  local ns=(vim.uv.hrtime()-start)/iterations;assert(count==iterations)
  rows[#rows+1]={case=case[1],engine=engine,ns=ns,checksum=count}
 end
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
