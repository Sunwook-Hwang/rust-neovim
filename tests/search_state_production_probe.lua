local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_search_state_snapshot(void);void reovim_search_state_set(int,const char*,int);void reovim_search_state_direction(int,bool);void reovim_search_state_character(int,int);AutoCmdArray reovim_search_state_match(int);bool reovim_search_state_white(int);int reovim_search_state_case(const char*);void api_free_array(AutoCmdArray);]]
local lib=ffi.load(os.getenv('REOVIM_SEARCH_LIBRARY'))
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function array(a)local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t end
local function snapshot()return {array(lib.reovim_search_state_snapshot()),vim.v.searchforward,vim.fn.getreg('/')}end
local rows={};local function record(label,fn)local ok,res=pcall(fn);assert(ok,res);rows[#rows+1]={label,res or false,snapshot()}end
jit.off(record,true)
vim.api.nvim_buf_set_lines(0,0,-1,false,{'(alpha ALPHA) {alpha}','目录 αΑ','', '  \t','[x(y)]'})
for slot=0,1 do for variant=0,1 do for _,text in ipairs({'','alpha','目录 αΑ'})do record('set '..slot..' '..variant..' '..text,function()lib.reovim_search_state_set(slot,text,variant)end)end end end
for _,dir in ipairs({0,47,63,255})do record('direction '..dir,function()lib.reovim_search_state_direction(dir,false)end)end
record('reset direction',function()lib.reovim_search_state_direction(63,true)end)
for _,dir in ipairs({-1,0,1,3})do for _,until_value in ipairs({-1,0,1,3})do record('character '..dir..' '..until_value,function()lib.reovim_search_state_character(dir,until_value)end)end end
for line=1,5 do record('white '..line,function()return lib.reovim_search_state_white(line)end)end
for _,ic in ipairs({false,true})do for _,scs in ipairs({false,true})do vim.o.ignorecase=ic;vim.o.smartcase=scs;for _,pat in ipairs({'alpha','ALPHA','目录','αΑ','\\Cfoo','é','\\_́A','\\%́A','\\v_́A','\\v%́A',string.rep('a',4096)})do record('case '..tostring(ic)..' '..tostring(scs)..' '..pat,function()return lib.reovim_search_state_case(pat)end)end end end
for _,position in ipairs({{1,0},{1,6},{1,14},{5,0},{5,2}})do for _,init in ipairs({0,40,41,91,93})do vim.api.nvim_win_set_cursor(0,position);record('match '..position[1]..' '..position[2]..' '..init,function()return array(lib.reovim_search_state_match(init))end)end end
for _,pat in ipairs({'alpha','ALPHA','目录','^','$','missing'})do for _,max in ipairs({1,3,0})do
 vim.api.nvim_win_set_cursor(0,{1,0});vim.fn.setreg('/','saved-pattern')
 record('count '..pat..' '..max,function()local before=snapshot();local result=vim.fn.searchcount({pattern=pat,maxcount=max,timeout=0});assert(vim.fn.getreg('/')=='saved-pattern');return {before,result,vim.fn.searchcount({recompute=0,timeout=0})}end)
end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
