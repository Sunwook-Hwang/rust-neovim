-- Direct eval_map_expr/security/value contracts; no editor key loop or attached UI.
jit.off() -- eval_map_expr reenters Lua through Native callbacks.
local ffi=require('ffi')
ffi.cdef[[char *check_map(char *,int,int,int,int,void **,int *,int *); char *eval_map_expr(void *,int);void xfree(void *);extern int secure,sandbox;]]
local rows={}
local function hex(s)return(s:gsub('.',function(c)return string.format('%02x',c:byte())end))end
local function evaluate(lhs)
 local entry=ffi.new('void *[1]');local local_map=ffi.new('int[1]');local lua=ffi.new('int[1]');local key=ffi.new('char[?]',#lhs+1,lhs)
 ffi.C.check_map(key,1,1,0,0,entry,local_map,lua);assert(entry[0]~=nil)
 local cursor=vim.api.nvim_win_get_cursor(0);vim.v.errmsg=''
 local value=ffi.C.eval_map_expr(entry[0],65)
 local result=value~=nil and hex(ffi.string(value))or '<null>'
 if value~=nil then ffi.C.xfree(value)end
 assert(vim.deep_equal(cursor,vim.api.nvim_win_get_cursor(0)))
 return{result,vim.v.errmsg}
end
for _,replace in ipairs({false,true})do
 for i,callback in ipairs({function()return '한🙂'end,function()return '<Tab>'end,function()return 'a\0b'end,function()return 42 end,function()error('mapped failure',0)end})do
  local lhs='zz'..i;vim.keymap.set('n',lhs,callback,{expr=true,replace_keycodes=replace});rows[#rows+1]={replace,i,evaluate(lhs)}
  vim.keymap.del('n',lhs)
 end
 for i,expression in ipairs({'"한🙂"','"<Tab>"','42','v:char','[1,2]','does_not_exist'})do
  local lhs='zzexpr'..i;vim.keymap.set('n',lhs,expression,{expr=true,replace_keycodes=replace});rows[#rows+1]={replace,expression,evaluate(lhs)};vim.keymap.del('n',lhs)
 end
end
for _,value in ipairs({42,true,'cmd','bogus',{},function()end})do
 local ok,result=pcall(vim.fn.histget,value,-1);rows[#rows+1]={'histget',type(value),ok,tostring(result)}
end
for _,secure in ipairs({0,1,2})do for _,sandbox in ipairs({0,1})do
 local old_secure,old_sandbox=ffi.C.secure,ffi.C.sandbox;ffi.C.secure=secure;ffi.C.sandbox=sandbox;vim.v.errmsg=''
 local ok,result=pcall(vim.fn.histadd,':','secure contract');local new_secure=ffi.C.secure
 ffi.C.secure=old_secure;ffi.C.sandbox=old_sandbox;rows[#rows+1]={'secure',secure,sandbox,ok,tostring(result),new_secure,vim.v.errmsg}
end end
io.write(vim.json.encode(rows),'\n')
