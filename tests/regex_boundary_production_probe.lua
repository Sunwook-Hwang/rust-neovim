local ffi=require('ffi')
ffi.cdef[[typedef struct AutoCmdObj AutoCmdObj;typedef struct{char*data;size_t size;}AutoCmdString;typedef struct{size_t size,capacity;AutoCmdObj*items;}AutoCmdArray;struct AutoCmdObj{int type;union{bool boolean;int64_t integer;double floating;AutoCmdString string;AutoCmdArray array;void*dict[3];int luaref;}data;};AutoCmdArray reovim_regex_boundary_string(const char*,const char*,int,int,int,bool);AutoCmdArray reovim_regex_boundary_multi(const char*,int,int,int,bool);int reovim_regex_boundary_skip(const char*,int,int);void reovim_regex_boundary_null_free(void);void api_free_array(AutoCmdArray);]]
local lib=ffi.load(os.getenv('REOVIM_REGEX_LIBRARY'))
local function object(o)
 if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end
 error('Unexpected object kind '..o.type)
end
local function array(a)local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t end
local rows={};local function record(label,fn)vim.v.errmsg='';local ok,r=pcall(fn);assert(ok,r);rows[#rows+1]={label,r,vim.v.errmsg}end
jit.off(record,true)
vim.api.nvim_buf_set_lines(0,0,-1,false,{'alpha ALPHA','目录 αΑ','','start alpha','end alpha','é cafe'})
lib.reovim_regex_boundary_null_free()
for engine=0,2 do vim.o.regexpengine=engine
 for _,pat in ipairs({'alpha','ALPHA','^','$','a*','a\\+','\\(alpha\\)','alpha\\zs','alpha\\ze','start\\_.\\{-}end','\\n','[[:alpha:]]\\+','missing','\\('})do
  for _,ic in ipairs({false,true})do for _,flags in ipairs({1,17})do
   for mode=0,2 do for _,col in ipairs({0,2,6})do record('string '..engine..' '..pat..' '..tostring(ic)..' '..flags..' '..mode..' '..col,function()return array(lib.reovim_regex_boundary_string(pat,'alpha ALPHA\n目录 αΑ',col,flags,mode,ic))end)end end
   for _,pos in ipairs({{1,0},{2,3},{4,0},{6,0}})do record('multi '..engine..' '..pat..' '..tostring(ic)..' '..flags..' '..pos[1]..' '..pos[2],function()return array(lib.reovim_regex_boundary_multi(pat,pos[1],pos[2],flags,ic))end)end
  end end
 end
 for _,text in ipairs({'','alpha','αΑ','abcDEF','目录','é'})do for _,repl in ipairs({'\\U&','\\L&','\\u&','\\l&'})do record('subcase '..engine..' '..text..' '..repl,function()return vim.fn.substitute(text,'.*',repl,'')end)end end
end
for _,text in ipairs({'','alpha/next','alpha\\/quoted/','[a/]/next','\\V[/]x/','目录/next'})do for _,delim in ipairs({47,63,124})do for magic=0,1 do record('skip '..text..' '..delim..' '..magic,function()return lib.reovim_regex_boundary_skip(text,delim,magic)end)end end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
