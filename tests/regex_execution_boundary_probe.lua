local patterns={'^.$','^.*$',[[\(a\)\(b\)]],[[\(a\)\1]],[[\<a\>]],[[a\@=a]],[[a\@<=b]],[[\Z^.$]],[[\c^a$]],[=[^[[:alpha:]]\+$]=],[[^\(.*\)$]],[[\%1c.]]}
local texts={'','a','A','ab','aa','한','🙂','é','áb','ل','لا','xلاy','\r','\n',string.char(255),string.char(226,130),'a'..string.char(255),'á'}
local function hex(s)return(s:gsub('.',function(c)return('%02x'):format(c:byte())end))end
local rows={}
for _,engine in ipairs({1,2})do
 for _,arabic in ipairs({false,true})do
  for _,bidi in ipairs({false,true})do
   for _,ic in ipairs({false,true})do
    vim.o.regexpengine=engine;vim.o.arabicshape=arabic;vim.o.termbidi=bidi;vim.o.ignorecase=ic
    for i,p in ipairs(patterns)do
     for j,s in ipairs(texts)do
      local values=vim.fn.matchlist(s,p);local captures={};for k,v in ipairs(values)do captures[k]=hex(v)end
      rows[#rows+1]={engine,arabic,bidi,ic,i,j,vim.fn.match(s,p),captures}
     end
    end
   end
  end
 end
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
