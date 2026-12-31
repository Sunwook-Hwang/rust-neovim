-- Production capture and syntax external-capture restoration, including unused slots.
local report={}
local function hex(s)return(s:gsub('.',function(c)return string.format('%02x',c:byte())end))end
local texts={'','ab','abab','aaaa','abc123','한글🙂é','éé',string.char(255)..'ab'}
for _,engine in ipairs({0,1,2})do
 vim.o.regexpengine=engine
 for count=1,9 do
  local patterns={string.rep([[\(a\?\)]],count),string.rep([[\(a\|b\)]],count),[[\(a\)\@=a]],[[\(a\)\?\1]],[[\(a\|ab\)*b]],[[\(é\)\+]]}
  patterns[#patterns+1]=string.rep([[\(a\?\)]],count)..'\\'..count
  for _,pat in ipairs(patterns)do
   for _,text in ipairs(texts)do
    local ok,value=pcall(function()return {vim.fn.matchlist(text,pat),vim.fn.matchstrpos(text,pat),vim.fn.substitute(text,pat,[[\=string(submatch(0,1))]],'g')}end)
    report[#report+1]={engine,count,pat,hex(text),ok,hex(vim.inspect(value))}
   end
  end
 end
 vim.cmd('enew!');vim.api.nvim_buf_set_lines(0,0,-1,false,{'ABCDEFGHI start','inside 한글🙂é','ABCDEFGHI end','ABXDEFGHI start','inside','ABXDEFGHI end'})
 vim.cmd('syntax clear')
 vim.cmd([[syntax region RExternal start=/\z(A\)\z(B\)\z(C\)\z(D\)\z(E\)\z(F\)\z(G\)\z(H\)\z(I\) start/ end=/\z1\z2\z3\z4\z5\z6\z7\z8\z9 end/]])
 vim.cmd('syntax sync fromstart')
 for _,edit in ipairs({{4,'ABCDEFGHI start'},{1,'ABXDEFGHI start'},{1,'ABCDEFGHI start'}})do
  vim.fn.setline(edit[1],edit[2])
  local names={}
  for row=1,6 do for col=1,#vim.fn.getline(row)do names[#names+1]=vim.fn.synIDattr(vim.fn.synID(row,col,1),'name')end end
  report[#report+1]={engine,'external9',edit,names}
 end
end
vim.fn.writefile({vim.json.encode(report)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
