-- Function/API state contracts;no redraw workload or timing.
local a,rows=vim.api,{}
local function record(name,f)local trace=assert(io.open(vim.env.REOVIM_TRACE,"a"));trace:write(name,"\n");trace:close();local ok,result=pcall(f);rows[#rows+1]={name,ok,result==nil and vim.NIL or result}end
local function call(name,...)
 local args={...};record(name..'/'..#rows..'/'..vim.inspect(args),function()local ok,result=pcall(a[name],unpack(args));return{ok,result==nil and vim.NIL or result}end)
end
for _,output in ipairs({false,true})do
 for _,source in ipairs({'','echo "hello"','echon "hello"','echo "한"','echo 1 | echo 2','let g:fixture_exec=1','throw "fixture"','bogus_command','echo "first"\nthrow "fixture"','let s:fixture=3\necho s:fixture','let x =<< END\nline1\n한\nEND\necho x','echo nvim_exec2("echo 7", {"output": v:true}).output','let g:fixture_exec=2\000echo "suffix"'})do
  call('nvim_exec2',source,{output=output});call('nvim_exec2','echo "restore"',{output=true});call('nvim_eval','get(g:, "fixture_exec", 0)')
 end
end
for _,command in ipairs({'','let g:fixture_command=4','echo "ok"','throw "fixture"','bogus_command','let g:fixture_command=5\000echo "suffix"'})do call('nvim_command',command);call('nvim_eval','get(g:, "fixture_command", 0)')end
for _,expr in ipairs({'','1','-1','9223372036854775807','1.25','"한"','"a\\x00b"','[1, {"x": [2, v:true]}]','v:null','v:false','0/0','unknown_variable','1 +','[1,2','nvim_eval("1+2")','map([1,2], "nvim_eval(string(v:val))")','function("len")','1\000+2'})do call('nvim_eval',expr);call('nvim_eval','1+2')end
call('nvim_exec2',[=[
function! FixtureSum(...) abort
 return a:000
endfunction
function! FixtureThrow() abort
 throw 'fixture-call'
endfunction
function! FixtureNested(x) abort
 return nvim_call_function('len',[a:x])
endfunction
let g:fixture_dict={'value': 9}
function! g:fixture_dict.Method(x) dict abort
 return self.value + a:x
endfunction
let g:fixture_dict.notfunc=3
let g:fixture_dict.partial=function('len',[[]])
]=],{})
for _,name in ipairs({'len','FixtureSum','FixtureThrow','FixtureNested','missing',''})do
 for _,args in ipairs({{},{{1,2}},{'한'},{1,'text',{nested={1,false}}}})do call('nvim_call_function',name,args)end
end
for _,n in ipairs({19,20,21})do local args={};for i=1,n do args[i]=i end;call('nvim_call_function','FixtureSum',args)end
for _,input in ipairs({'g:fixture_dict','{}','[]','missing',{}, {value=5},true,42})do
 for _,name in ipairs({'Method','notfunc','partial','missing','FixtureSum',''})do call('nvim_call_dict_function',input,name,{2})end
end
local expressions={'','1','9223372036854775808','18446744073709551615','18446744073709551616','1.25','1.0e-3',"'single''quote'",'"한\\n\\x00"','&l:tabstop','&g:background','foo','g:foo','{"key": [1,2]}','foo.bar','$HOME','@a','@','1==#2','1 isnot?2','-1+2*3','!v:true','f(1,2)','a ? b : c','a[1:2]','{x -> x+1}','let x = 3','x += 1','x -= 1','x .= "s"','x = [1,2]','a,b','1 2','1 | echo 2','[1,','"unterminated','a->{x -> x}','foo{1}bar','1\000+2'}
for _,expr in ipairs(expressions)do for _,flags in ipairs({'','m','E','l','lm','El','Elm','mm','x','\000','m\000','\255'})do for _,hl in ipairs({false,true})do if not (flags:find('l',1,true) and (expr=='{x -> x+1}')) then call('nvim_parse_expression',expr,flags,hl)end end end end
local function clean(v)
 if type(v)=='string' then return {bytes=(v:gsub('.',function(c)return string.format('%02x',c:byte())end))}end
 if type(v)~='table' then return v end
 local boolean_keys=false;for key in pairs(v)do if type(key)=='boolean' then boolean_keys=true end end
 local out={};for key,value in pairs(v)do out[boolean_keys and tostring(key) or key]=clean(value)end;return out
end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(clean(rows)));f:close();vim.cmd('qa!')
