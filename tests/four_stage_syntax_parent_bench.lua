-- Actual production syntax_start/get_syntax_attr owners, including nested services.
local ffi=require('ffi')
ffi.cdef[[extern void *curwin;void syntax_start(void *,int);int get_syntax_attr(int,bool *,bool);]]
vim.o.swapfile=false
local rows,contracts={},{}
local texts={{'empty',''},{'ascii_short','alpha beta 12'},{'ascii_long',string.rep('alpha beta value_12 ',24)},{'unicode_short','alpha 한글🙂 beta'},{'unicode_long',string.rep('alpha 한글🙂é beta ',24)},{'combining','é alpha é'},{'invalid','alpha'..string.char(255)..' beta'},{'limit80',string.rep('a',80)},{'limit81',string.rep('a',81)},{'overlong_ascii',string.rep('a',4096)},{'overlong_unicode',string.rep('한글',512)}}
for _,engine in ipairs({1,2})do
 for _,mode in ipairs({'keyword','region','python'})do
  for _,entry in ipairs(texts)do
   vim.o.regexpengine=engine;vim.cmd('enew!');vim.bo.iskeyword='@,48-57,_,128-255'
   vim.api.nvim_buf_set_lines(0,0,-1,true,{entry[2],entry[2]})
   vim.cmd('syntax clear')
   if mode=='python'then vim.cmd('runtime syntax/python.vim')
   else
    vim.cmd('syntax keyword RWord alpha beta é 한글 value_12')
    if mode=='region'then vim.cmd('syntax region RRegion start=/alpha/ end=/beta/ contains=RWord');vim.cmd([[syntax match RNumber /\d\+/ containedin=ALL]])end
   end
   local spell=ffi.new('bool[1]');local loops=tonumber(vim.env.SYNTAX_WORD_LOOPS)or 1000
   if #entry[2]>100 then loops=math.floor(loops/4)end
   if #entry[2]>1000 then loops=10 end
   local function run()ffi.C.syntax_start(ffi.C.curwin,1);return ffi.C.get_syntax_attr(#entry[2],spell,false)end
   for _=1,20 do run()end
   local checksum=0;local start=vim.uv.hrtime()
   for _=1,loops do checksum=checksum+run()end
   rows[#rows+1]={condition=engine..'/'..mode..'/'..entry[1],ns=(vim.uv.hrtime()-start)/loops,loops=loops,checksum=checksum,spell=spell[0]}
   local names={};for col=1,#entry[2]+1 do names[#names+1]=vim.fn.synIDattr(vim.fn.synID(1,col,1),'name')end
   contracts[#contracts+1]={engine,mode,entry[1],names,spell[0]}
  end
 end
end
io.stdout:write(vim.json.encode({rows=rows,contracts=contracts}));vim.cmd('qa!')
