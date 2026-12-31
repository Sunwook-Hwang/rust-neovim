local report={}
local texts={'','a','aaa','ba','한글','éa','a\nb',string.char(255)..'a'}
local patterns={[[\%(a\|\)\+]],[[\%(\)\@=a]],[[a\@<=b]],[[\(a\)\?\1]],[[\%(a\)\{-}]],[[\%(\|a\)*b]],[[^\%(\)a$]]}
for _,n in ipairs({0,1,8,32,128,512,1700}) do
  patterns[#patterns+1]=string.rep([[\%(\)]],n)..[[a\?]]
  patterns[#patterns+1]=string.rep([[\%(]],n)..[[a\?]]..string.rep([[\)]],n)
end
vim.o.regexpengine=2
for i,pattern in ipairs(patterns) do
  for j,text in ipairs(texts) do
    local ok,value=pcall(function() return {vim.fn.matchstrpos(text,pattern),vim.fn.matchlist(text,pattern),vim.fn.substitute(text,pattern,'X','g')} end)
    report[#report+1]={tostring(i)..':'..j,ok,vim.inspect(value):gsub('.',function(c) return ('%02x'):format(c:byte()) end)}
  end
end
vim.fn.writefile({vim.json.encode(report)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
