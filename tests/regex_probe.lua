-- Literal fast paths and BT/NFA state restoration through actual Vimscript calls.
local report={}
local function check(expr)
 local ok,value=pcall(vim.fn.eval,'string('..expr..')')
 report[#report+1]={ok,(tostring(value):gsub('.',function(c)return ('%02x'):format(c:byte())end))}
end
local texts={'', 'search_target search_target', 'áb äb', 'Ååſsİiı', 'אבשׁש',
 'لا لآ لٱ', '한🙂a', '\255\128abc', 'abc\r\ndef', 'abc\ndef', '\192\128abc', 'a\0b'}
local patterns={'search_target', 'abc', 'a', 'á', 'å', 's', 'i', '[a-z]', '[^a-z]',
 '[=a=]', '[[=a=]]', '[[.a.]]', '[[:invalid:]]','[', '[^]', '[-a]', '[a-]',
 [[a\{0,3}]], [[a\{-1,4}]], [[a\{3,1}]], [[a\{,3}]], [[a\{2,}]], [[a\{}]],
 [[a\{x}]], [[a\%d97]], [[\%x61]], [[\%u00e5]], [[\%U0001f642]],
 [[\(a\)\1]], [[\(a*\)*]], [[\(a\|ab\)*]], [[a\@=a]], [[a\@!b]],
 [[a\@<=b]], [[a\@<!b]], [[a\zs\ze]], [[a\ze\zs]], [[\Zab]],
 [[\(a\)\@=\1]], [[\_.*b]], [[\%>1c.]], [[\%<3c.]], [[^abc$]], [[\v(a|b)+]]}
for _,class in ipairs({'alnum','alpha','backspace','blank','cntrl','digit','escape','fname',
 'graph','ident','keyword','lower','print','punct','return','space','tab','upper','xdigit'}) do
 patterns[#patterns+1]='[[:'..class..':]]*'
end
for engine=0,2 do
 vim.o.regexpengine=engine
 for _,ignore in ipairs({false,true}) do
  vim.o.ignorecase=ignore
  for _,text in ipairs(texts) do
   for _,pattern in ipairs(patterns) do
    local t,p=vim.fn.string(text),vim.fn.string(pattern)
    check('matchlist('..t..','..p..')')
    check('matchstrpos('..t..','..p..')')
    check('substitute('..t..','..p..',"X","g")')
    check('substitute('..t..','..p..',"\\=string(submatch(0,1))","g")')
   end
  end
 end
end
for _,cpo in ipairs({'','l','lM'}) do
 vim.o.cpoptions=cpo
 for _,pattern in ipairs({'[\\t]', '[\\n]', '[\\x41]', '[]-a]', '[\\]]'}) do
  check('matchstrpos("a\\tb",'..vim.fn.string(pattern)..')')
 end
end
for _,vts in ipairs({'','0','1','2,3,5','1,','-1','0,1','10000','2147483648','4294967297'}) do
 local ok,err=pcall(function() vim.o.vartabstop=vts end)
 report[#report+1]={ok,ok and vim.fn.strdisplaywidth('\t\t\tX') or tostring(err)}
end
local f=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));f:write(vim.json.encode(report));f:close()
vim.cmd('qa!')
