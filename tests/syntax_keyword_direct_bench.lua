-- Actual original C static keyword owner versus actual Rust host/export.
local ffi=require('ffi')
ffi.cdef[[
extern char _mh_execute_header[]; extern char reovim_syntax_host[];
extern void *curwin;
void syntax_start(void *,int);int get_syntax_attr(int,bool *,bool);
int reovim_check_keyword_id(char *,int,int *,int *,short **,void *,int *,const void *);
]]
local original=vim.env.KEYWORD_VARIANT=='C'
local check=original and ffi.cast('int (*)(char *,int,int *,int *,short **,void *,int *)',ffi.cast('char *',ffi.C._mh_execute_header)+tonumber(vim.env.KEYWORD_C_OFFSET))or ffi.C.reovim_check_keyword_id
local rows={}
for _,ignore in ipairs({false,true})do
 for _,entry in ipairs({{'empty',''},{'hit','alpha'},{'miss','other'},{'key80',string.rep('a',80)},{'key81',string.rep('a',81)},{'word4096',string.rep('a',4096)},{'unicode','한글'},{'combining','é'},{'unicode_long',string.rep('한글',512)},{'invalid','alpha'..string.char(255)}})do
  vim.cmd('enew!');vim.bo.iskeyword='@,48-57,_,128-255';vim.api.nvim_buf_set_lines(0,0,-1,true,{entry[2]})
  vim.cmd('syntax clear');vim.cmd(ignore and 'syntax case ignore'or'syntax case match');vim.cmd('syntax keyword RWord alpha 한글 é '..string.rep('a',80))
  ffi.C.syntax_start(ffi.C.curwin,1);ffi.C.get_syntax_attr(0,nil,false)
  local text=ffi.new('char[?]',#entry[2]+1,entry[2]);local ending=ffi.new('int[1]',777);local flags=ffi.new('int[1]',777);local nextlist=ffi.new('short *[1]');local cchar=ffi.new('int[1]',777)
  local function run()if original then return check(text,0,ending,flags,nextlist,nil,cchar)else return check(text,0,ending,flags,nextlist,nil,cchar,ffi.C.reovim_syntax_host)end end
  local expected=run();for _=1,100 do assert(run()==expected)end
  local loops=5000;local sum=0;local start=vim.uv.hrtime();for _=1,loops do sum=sum+run()end
  rows[#rows+1]={case=entry[1],ignore=ignore,ns=(vim.uv.hrtime()-start)/loops,result=expected,ending=ending[0],flags=flags[0],next_empty=nextlist[0]==nil,cchar=cchar[0],checksum=sum}
 end
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
