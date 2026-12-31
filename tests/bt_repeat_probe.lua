local texts={'','a','aaaaaaaaaa','abcá🙂abc','한글🙂é','a'..string.char(0xe2,0x82),('abc123XYZ_'):rep(80),('á🙂'):rep(40),('한글🙂'):rep(40)}
for n=1,40 do texts[#texts+1]=('abcz'):rep(n)..'é🙂end' end
for b=1,255 do texts[#texts+1]=('abc'):rep(10)..string.char(b)..'tail' end
local patterns={'.*','.*end','^.*$',[[.\{0,1}]],[[.\{0,8}]],[[.\{0,9}]],[[.\{0,31}]],[[.\{-}end]],'[abc]*','[^abc]*','[abc123XYZ_]*','[^xyz012]*','[á🙂]*','[^한글]*','[A-Zabc]*','[abc]*end',[[\_.*]],[[\_[abc]*]],[[\_[^abc]*]],[[\([abc]*\)\1]],[[[abc]\{0,8}]],[[[abc]\{0,9}]],[[[abc]\{-}end]]}
local report={}
local function hex(s)return (s:gsub('.',function(c)return ('%02x'):format(c:byte())end))end
for _,ic in ipairs({false,true}) do
 vim.o.ignorecase=ic
 for i,text in ipairs(texts) do
  for j,pat in ipairs(patterns) do
   local ok,res=pcall(function()return {vim.fn.matchstr(text,[[\%#=1]]..pat),vim.fn.matchend(text,[[\%#=1]]..pat)}end)
   report[#report+1]={tostring(ic)..':'..i..':'..j,hex(vim.json.encode({ok,res}))}
  end
 end
end
for _,ic in ipairs({false,true}) do
 vim.o.ignorecase=ic
 for _,pat in ipairs({[[\_.*end]],[[\_[abc]*end]],[[\_[^xyz]*end]]}) do
  vim.api.nvim_buf_set_lines(0,0,-1,true,{('abc'):rep(40),'',('abc'):rep(20)..'é🙂',('abc'):rep(20)..'end'})
  vim.api.nvim_win_set_cursor(0,{1,0})
  local ok,res=pcall(function()return vim.fn.searchpos([[\%#=1]]..pat,'nW')end)
  report[#report+1]={tostring(ic)..':buffer:'..pat,hex(vim.json.encode({ok,res}))}
 end
end
vim.fn.writefile({vim.json.encode(report)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
