-- API command function contracts without UI attachment, typing/redraw loop or timing.
local a,rows=vim.api,{}
vim.o.swapfile=false
local b=a.nvim_create_buf(true,false);a.nvim_set_current_buf(b);local root=a.nvim_get_current_win()
local function record(name,fn)local ok,v=pcall(fn);rows[#rows+1]={name,ok,v==nil and vim.NIL or v}end
local function attempt(fn)local ok,v=pcall(fn);return {ok,v==nil and vim.NIL or v}end
local function reset()a.nvim_set_current_buf(b);a.nvim_buf_set_lines(b,0,-1,true,{'one','two','three','four'});a.nvim_win_set_cursor(root,{1,0})end
reset()
for _,text in ipairs({'','1','1,2','aboveleft','silent','echo 1','echo "a b"','silent! echo 1','2verbose echo 1','1tab echo 1','filter /x/ echo "x"','filter! // echo 1','map a b  c','map a    b\tc ','noremap <Space> x  y','unmap a','abbrev x y  z','set number','1,3delete','%print','2put a','wincmd w','copen 10','unknown','echo a\000b','echo 1\necho 2','echo 한','keepalt aboveleft vertical split','silent! noautocmd echo 1 | echo 2'})do
 record('parse '..#rows,function()return attempt(function()return a.nvim_parse_cmd(text,{})end)end)
end
local options={ {},{nargs=0},{nargs=1},{nargs=2},{nargs='*'},{nargs='?'},{nargs='+'},{nargs=''},{nargs='xx'},{nargs=false},
 {range=true},{range=false},{range='%'},{range=3},{range=-1},{range='x'},{range={}},
 {count=true},{count=false},{count=3},{count=-1},{count='x'},{range=true,count=true},
 {addr='lines'},{addr='buffers'},{addr='windows'},{addr='other'},{addr='bad'},{addr=1},
 {bang=true},{bar=true},{register=true},{keepscript=true},{force=false},
 {complete='file'},{nargs='*',complete='file'},{nargs='*',complete='custom,ContractComplete'},
 {nargs='*',complete='custom'},{nargs='*',complete='bad'},{nargs='*',complete=42},
 {nargs='*',complete=function()return {'one','two'}end},{preview=function()return 0 end},{preview='bad'},
 {desc='described'},{desc=false},
}
for _,name in ipairs({'Contract','lower','A1','A!','', '한'})do for _,opts in ipairs(options)do
 record('create '..name..' '..#rows,function()
  local out=attempt(function()a.nvim_create_user_command(name,'echo "created"',vim.deepcopy(opts))end)
  local info=a.nvim_get_commands({});local metadata=info[name] or vim.NIL
  if info[name]then a.nvim_del_user_command(name)end
  return {out,metadata}
 end)
end end
for _,cmd in ipairs({'echo "command"',42,false,{},function(o)vim.g.command_call={o.args,o.fargs,o.bang,o.count,o.range,o.line1,o.line2,o.reg,o.mods,o.smods}end})do
 record('create command type '..#rows,function()
  local out=attempt(function()a.nvim_create_user_command('Contract',cmd,{nargs='*',bang=true,range=true,register=true})end)
  local info=a.nvim_get_commands({}).Contract or vim.NIL
  local executed=attempt(function()return a.nvim_cmd({cmd='Contract',args={'one','two'},bang=true,range={1,2},reg='a'},{output=true})end)
  local state=vim.g.command_call or vim.NIL;vim.g.command_call=nil
  if a.nvim_get_commands({}).Contract then a.nvim_del_user_command('Contract')end
  return {out,info,executed,state}
 end)
end
for _,id in ipairs({b,0,-1,999999})do
 record('buffer commands '..id,function()
  local out=attempt(function()a.nvim_buf_create_user_command(id,'LocalContract','echo "local"',{nargs='?'})end)
  local metadata=attempt(function()return a.nvim_buf_get_commands(id,{})end)
  local deleted=attempt(function()a.nvim_buf_del_user_command(id,'LocalContract')end)
  return {out,metadata,deleted}
 end)
 for _,builtin in ipairs({false,true})do record('get buffer builtin '..id..tostring(builtin),function()return attempt(function()return a.nvim_buf_get_commands(id,{builtin=builtin})end)end)end
end
for _,name in ipairs({'Missing','Missing\000suffix',''})do record('delete '..#rows,function()return attempt(function()a.nvim_del_user_command(name)end)end)end
record('global builtin',function()return attempt(function()return a.nvim_get_commands({builtin=true})end)end)
local executions={ {},{cmd=''},{cmd='',range={2}},{cmd='',mods={silent=true}},{cmd='unknown'},{cmd='echo',args={'"hello"'}},
 {cmd='echo',args={true,42}},{cmd='echo',args={' '}},{cmd='echo',args={'\t'}},{cmd='echo',args={'\000'}},{cmd='echo',args={{}}},
 {cmd='print',range={1,2}},{cmd='print',range={-1}},{cmd='print',range={4,1}},{cmd='print',range={1,2,3}},
 {cmd='print',count=2},{cmd='print',count=-1},{cmd='print',reg='a'},{cmd='print',bang=true},
 {cmd='delete',range={1,2},reg='a'},{cmd='put',reg='a'},{cmd='put',reg='='},{cmd='put',reg='ab'},{cmd='put',reg='!'},{cmd='put',count=2147483648},
 {cmd='copen',args={'10'}},{cmd='copen',args={10},count=2},{cmd='copen',args={'abc'}},
 {cmd='echo',args={'"captured"'},magic={file=false,bar=false}},{cmd='echo',magic={file=42}},
 {cmd='echo',args={'"x"'},mods={silent=true}},{cmd='echo',args={'"x"'},mods={emsg_silent=true}},
 {cmd='echo',args={'"x"'},mods={filter={pattern='x',force=false}}},{cmd='echo',args={'"x"'},mods={filter={pattern='',force=true}}},
 {cmd='echo',args={'"x"'},mods={filter={pattern='['}}},{cmd='echo',mods={filter={pattern=1}}},
 {cmd='echo',mods={split='bad'}},{cmd='echo',mods={split='leftabove',vertical=true,horizontal=true}},
 {cmd='echo',mods={tab=-1,verbose=-1}},{cmd='echo',mods={tab=2147483648,verbose=2147483648}},
 {cmd='echo',args={'"x"'},mods={sandbox=true}},{cmd='set',args={'number'},mods={sandbox=true}},
 {cmd='echoerr',args={'"expected error"'}},{cmd='echon',args={'"no newline"'}},
}
for _,cmd in ipairs(executions)do for _,output in ipairs({false,true})do
 record('execute '..#rows,function()
  reset();local out=attempt(function()return a.nvim_cmd(cmd,{output=output})end)
  for _,w in ipairs(a.nvim_list_wins())do if w~=root then a.nvim_win_close(w,true)end end
  a.nvim_set_current_win(root)
  return {out,a.nvim_buf_get_lines(b,0,-1,true),a.nvim_win_get_cursor(root)}
 end)
end end
record('CmdUndefined registration',function()
 local g=a.nvim_create_augroup('api-command-contract',{clear=true})
 a.nvim_create_autocmd('CmdUndefined',{group=g,pattern='LateContract',once=true,callback=function()a.nvim_create_user_command('LateContract','echo "late"',{})end})
 local out=attempt(function()return a.nvim_cmd({cmd='LateContract'},{output=true})end)
 a.nvim_del_augroup_by_id(g);if a.nvim_get_commands({}).LateContract then a.nvim_del_user_command('LateContract')end
 return out
end)
record('capture nested restore',function()
 a.nvim_create_user_command('NestedContract',function()vim.g.inner_capture=a.nvim_cmd({cmd='echo',args={'"inner"'}},{output=true});a.nvim_echo({{'outer'}},false,{})end,{})
 local outer=a.nvim_cmd({cmd='NestedContract'},{output=true});a.nvim_del_user_command('NestedContract')
 return {outer,vim.g.inner_capture,a.nvim_cmd({cmd='echo',args={'"after"'}},{output=true})}
end)
local ffi=require('ffi')
ffi.cdef[[typedef struct CObj CObj;typedef struct{char*data;size_t size;} CString;typedef struct{size_t size,capacity;CObj *items;} CArray;struct CObj{int type;union{bool boolean;int64_t integer;double floating;CString string;CArray array;void *dict[3];int luaref;}data;};CArray api_command_fixture_types(void);void api_free_array(CArray);]]
local fixture=ffi.load(vim.env.REOVIM_API_SNAPSHOT)
record('Native Object tags/extrema',function()
 local ar=fixture.api_command_fixture_types();local out={}
 for i=0,tonumber(ar.size)-1 do local v=ar.items[i]
  if v.type==2 then out[#out+1]=tonumber(v.data.integer)
  elseif v.type==4 then out[#out+1]=ffi.string(v.data.string.data,v.data.string.size)else error('Native type '..tonumber(v.type))end
 end
 ffi.C.api_free_array(ar);return out
end)
local function bytes(v)
 if type(v)=='function'then return {lua_function=true}
 elseif type(v)=='string'then v=v:gsub('at 0x%x+','at <address>'):gsub('function: 0x%x+','function: <address>');return {bytes=(v:gsub('.',function(c)return string.format('%02x',c:byte())end))}
 elseif type(v)=='table'then local r={};for k,x in pairs(v)do r[k]=bytes(x)end;return r end;return v
end
for _,r in ipairs(rows)do r[3]=bytes(r[3])end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
