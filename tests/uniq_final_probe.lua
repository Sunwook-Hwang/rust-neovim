-- C/first/final uniq semantics including full-width integers and reentry.
local report={}
local function check(expr)
 local ok,value=pcall(vim.fn.eval,'string('..expr..')')
 if not ok then value=tostring(value):match('(E%d+:.*)') or tostring(value) end
 report[#report+1]={ok,(tostring(value):gsub('.',function(c)return ('%02x'):format(c:byte())end))}
end
vim.cmd([[
function! Opt2Cmp(a,b)
 return a:a == a:b ? 0 : 1
endfunction
function! Opt2Nested(a,b)
 call uniq([7,7,8])
 return a:a == a:b ? 0 : 1
endfunction
function! Opt2Error(a,b)
 throw 'uniq-error'
endfunction
]])
local lists={'[]','[0]','[1,1,2,2,1]','[-1,-1,0,0,1,1]',
 '[-9223372036854775808,-9223372036854775808,9223372036854775807,9223372036854775807]',
 '[9007199254740992,9007199254740993,9007199254740993]',
 [=[['A','a','한','한','🙂','á','á']]=],
 [=[[1,'1',1.0,v:true,v:false,0,'0',[],[],{},{}]]=],
 [=[['10','2','02',2,2,10,10]]=],
 'repeat([0,0,1,1,-1,-1],64)'}
for _,list in ipairs(lists) do
 for _,mode in ipairs({'',",'i'",",'n'",",'N'",",'f'",",'l'",",function('Opt2Cmp')",",function('Opt2Nested')",",function('Opt2Error')"}) do
  check('uniq('..list..mode..')')
 end
end
for _,mode in ipairs({'',",'i'",",'n'",",'N'",",'f'"})do
 check('sort([10,2,-1,2,0]'..mode..')')
end
check("uniq([1,1,2],function('Opt2Cmp',[]))")
local f=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));f:write(vim.json.encode(report));f:close()
vim.cmd('qa!')
