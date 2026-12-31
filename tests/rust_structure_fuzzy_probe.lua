-- Untimed actual production fuzzy calls: scores, positions, callbacks and options.
local ffi=require('ffi')
ffi.cdef[[int fuzzy_match_str(char *,const char *);]]
local records={}
local function record(label,fn)
 local ok,value=pcall(fn);records[#records+1]={label,ok,vim.inspect(value)}
end
local strings={'','abc','ABC','a-b_c','/usr/local/bin','fooBar','한글🙂','áb','👩‍👩‍👧___B','لاأإآ___B','Σσς___B','\xc0\x80___B','\xed\xa0\x80___B','\xf8\x80\x80\x80\x80___B','\xfc\x80\x80\x80\x80\x80___B'}
for b=1,255 do strings[#strings+1]='a'..string.char(b)..'___B' end
local patterns={'','a','A','ab','B','a b','a\tb','한🙂','á','foB','zz'}
for _,casemap in ipairs({'internal,keepascii','internal',''})do
 vim.o.casemap=casemap
 for _,arabic in ipairs({false,true})do for _,bidi in ipairs({false,true})do
  vim.o.arabicshape=arabic;vim.o.termbidi=bidi
  for i,text in ipairs(strings)do for j,pattern in ipairs(patterns)do
   record(('score/%s/%s/%s/%d/%d'):format(casemap,tostring(arabic),tostring(bidi),i,j),function()return ffi.C.fuzzy_match_str(ffi.cast('char *',text),pattern)end)
  end end
 end end
end
vim.o.casemap='internal,keepascii';vim.o.arabicshape=false;vim.o.termbidi=false
for _,n in ipairs({1,2,3,7,31,32,63,64,511,512,1023,1024,1025})do
 local text=('a'):rep(1024);local pattern=('a'):rep(n)
 record('long/score/'..n,function()return ffi.C.fuzzy_match_str(ffi.cast('char *',text),pattern)end)
 record('long/positions/'..n,function()return vim.fn.matchfuzzypos({text},pattern,{matchseq=1})end)
end
for _,pattern in ipairs(patterns)do
 for _,seq in ipairs({false,true})do
  record('list/'..pattern..tostring(seq),function()return vim.fn.matchfuzzypos({'abc','a b','fooBar','한글🙂','áb'},pattern,seq and {matchseq=1}or{})end)
 end
 record('dict/'..pattern,function()return vim.fn.matchfuzzypos({{name='abc'},{name='a b'},{name=123}},pattern,{key='name'})end)
 record('callback/'..pattern,function()return vim.fn.matchfuzzypos({{name='abc'},{name='a b'}},pattern,{text_cb=function(x)return x.name end})end)
end
record('callback-appends',function()
 local input={{name='abc'},{name='abd'}};local calls=0
 local result=vim.fn.matchfuzzypos(input,'ab',{text_cb=function(x)calls=calls+1;if calls==1 then input[#input+1]={name='abe'}end;return x.name end})
 return {result,calls,#input}
end)
local leaders={'','\\','abcdef','한🙂',('x'):rep(48),('x'):rep(49),'\255','a\0b'}
local inputs={'<Leader>x<LocalLeader>y','X<LeAdEr>Y','<LocalLeader>','<lt><Leader>','abc','<C-a><Leader>','<Leader>á','<LocalLeader>\128'}
for _,cpo in ipairs({'','B'})do
 vim.o.cpo=cpo
 for i,leader in ipairs(leaders)do
  vim.g.mapleader=leader;vim.g.maplocalleader=leaders[#leaders-i+1]
  for j,input in ipairs(inputs)do for _,lt in ipairs({false,true})do for _,special in ipairs({false,true})do
   record(('termcodes/%s/%d/%d/%s/%s'):format(cpo,i,j,tostring(lt),tostring(special)),function()
    local result=vim.api.nvim_replace_termcodes(input,true,lt,special)
    return (result:gsub('.',function(c)return('%02x'):format(c:byte())end))
   end)
  end end end
 end
end
local file=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));file:write(vim.json.encode(records));file:close();vim.cmd('qa!')
