-- Actual production API parents; inclusive FFI/Lua services, not exclusive CPU.
vim.o.swapfile=false
local ffi=require('ffi')
ffi.cdef[[
typedef struct {char*data;size_t size;} AString;
typedef struct AObject AObject;typedef struct {size_t size,capacity;AObject*items;} AArray;
struct AObject {int kind;union {bool boolean;int64_t integer;double floating;AString string;AArray array;void*dict[3];int luaref;}data;};
typedef struct {int kind;char*message;} AError;
AArray string_to_array(AString,bool,void*);void api_free_array(AArray);
bool check_string_array(AArray,char*,bool,AError*);void api_clear_error(AError*);
]]
local loops=tonumber(vim.env.API_BENCH_LOOPS or '1000');local rows={}
local function bench(name,fn)
 local expected=fn();local samples={}
 for k=1,5 do local checksum=0;local t=vim.uv.hrtime();for i=1,loops do checksum=checksum+fn() end;samples[k]=(vim.uv.hrtime()-t)/loops;assert(checksum==expected*loops,name)end
 rows[#rows+1]={condition=name,ns=samples,checksum=expected}
end
local hold={}
for _,count in ipairs({0,1,8,16,17,128})do
 for _,kind in ipairs({'ascii','unicode','nul'})do
  local unit=kind=='ascii' and 'abc' or kind=='unicode' and '한🙂é' or 'a\000b';local text=count==0 and '' or string.rep(unit..'\r\n',count)
  hold[#hold+1]=text;local s=ffi.new('AString',{ffi.cast('char*',text),#text})
  bench('string_to_array/'..kind..'/'..count,function()local a=ffi.C.string_to_array(s,true,nil);local sum=tonumber(a.size);for i=0,tonumber(a.size)-1 do sum=sum+tonumber(a.items[i].data.string.size)end;ffi.C.api_free_array(a);return sum end)
 end
end
for _,n in ipairs({0,1,16,128})do
 local objects=ffi.new('AObject[?]',math.max(n,1));local text='hello';for i=0,n-1 do objects[i].kind=4;objects[i].data.string=ffi.new('AString',{ffi.cast('char*',text),#text})end
 local a=ffi.new('AArray',{n,n,objects});local e=ffi.new('AError[1]');e[0].kind=-1
 bench('check_string_array/valid/'..n,function()local ok=ffi.C.check_string_array(a,ffi.cast('char*','replacement'),true,e);assert(e[0].kind==-1);return ok and 1 or 0 end)
 if n>0 then objects[n-1].kind=2;bench('check_string_array/type-error/'..n,function()local ok=ffi.C.check_string_array(a,ffi.cast('char*','replacement'),true,e);assert(not ok and e[0].kind~=-1);local length=#ffi.string(e[0].message);ffi.C.api_clear_error(e);return length end)end
end
for _,n in ipairs({1,16,128})do
 local lines={};for i=1,n do lines[i]='abc한🙂é' end;vim.api.nvim_buf_set_lines(0,0,-1,true,lines)
 bench('get_lines/'..n,function()local a=vim.api.nvim_buf_get_lines(0,0,-1,true);return #a+#a[1]end)
 bench('set_lines/'..n,function()vim.api.nvim_buf_set_lines(0,0,-1,true,lines);return vim.api.nvim_buf_line_count(0)end)
end
bench('parse_cmd/short',function()return #vim.api.nvim_parse_cmd('echo 123',{}).args end)
bench('parse_expression/short',function()return #vim.api.nvim_parse_expression('1+2','',false).ast.type end)
bench('eval/short',function()return vim.api.nvim_eval('1+2')end)
bench('get_option/short',function()return vim.api.nvim_get_option_value('tabstop',{})end)
local ns=vim.api.nvim_create_namespace('api-final-bench');local id=vim.api.nvim_buf_set_extmark(0,ns,0,0,{virt_text={{'hello'}},virt_text_pos='eol'})
bench('extmark/set',function()return vim.api.nvim_buf_set_extmark(0,ns,0,0,{id=id,virt_text={{'hello'}},virt_text_pos='eol'})end)
bench('extmark/get-details',function()return #vim.api.nvim_buf_get_extmarks(0,ns,0,-1,{details=true})end)
local win=vim.api.nvim_open_win(0,false,{relative='editor',row=1,col=1,width=10,height=2,border='single'})
bench('win-config/enum',function()vim.api.nvim_win_set_config(win,{anchor='SE',style='minimal'});return vim.api.nvim_win_get_width(win)end);vim.api.nvim_win_close(win,true)
local group=vim.api.nvim_create_augroup('ApiFinalBench',{})
bench('autocmd/create-delete',function()local x=vim.api.nvim_create_autocmd('User',{group=group,pattern='ApiBench',command='let g:api_bench=1'});vim.api.nvim_del_autocmd(x);return 1 end)
local aid=vim.api.nvim_create_autocmd('User',{group=group,pattern='ApiBench',command='let g:api_bench=1'})
bench('autocmd/get-no-event',function()return #vim.api.nvim_get_autocmds({group=group})end)
bench('autocmd/get-event',function()return #vim.api.nvim_get_autocmds({group=group,event='User'})end)
vim.api.nvim_del_autocmd(aid)
for _,n in ipairs({1,4,8,32})do local pats={};for k=1,n do pats[k]='ApiPattern'..k end;local pattern=table.concat(pats,',')
 bench('autocmd/patterns/'..n,function()local id=vim.api.nvim_create_autocmd('User',{group=group,pattern=pattern,command='let g:api_bench=1'});vim.api.nvim_del_autocmd(id);return 1 end)
end
bench('eval/nested',function()return #vim.api.nvim_eval('[1,{"a":[2,{"b":[3,4]}]}]')end)
for _,n in ipairs({1,16})do for _,size in ipairs({32,4096})do for _,kind in ipairs({'ascii','nul'})do
 local text=kind=='ascii' and string.rep('a',size) or string.rep('a',size-1)..'\000';local lines={};for i=1,n do lines[i]=text end;vim.api.nvim_buf_set_lines(0,0,-1,true,lines)
 bench('get_lines/'..kind..'/'..n..'/'..size,function()local a=vim.api.nvim_buf_get_lines(0,0,-1,true);return #a+#a[1]end)
end end end
for _,n in ipairs({1,4,32})do local args={};for i=1,n do args[i]="'"..string.rep('a',64).."'"end
 bench('cmd/build-echo/'..n,function()return #vim.api.nvim_cmd({cmd='echo',args=args},{output=true})end)
end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode({loops=loops,samples=5,rows=rows,scope='Actual production API parent inclusive FFI/Lua/allocator;no exclusive CPU or E2E attribution'}));f:close();vim.cmd('qa!')
