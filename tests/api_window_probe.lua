-- Window/tab API contracts only; no attached UI or redraw/typing loop.
local a,rows=vim.api,{}
vim.o.swapfile=false
local function record(name,fn)local ok,v=pcall(fn);rows[#rows+1]={name,ok,v==nil and vim.NIL or v}end
local function call(name,...)local args={...};record(name..' '..#rows,function()local ok,v=pcall(a[name],unpack(args));return {ok,v==nil and vim.NIL or v}end)end
local b=a.nvim_create_buf(true,false);a.nvim_set_current_buf(b);a.nvim_buf_set_lines(b,0,-1,true,{'alpha','한🙂','a\000b','long line '..string.rep('x',100),'tail'})
local first=a.nvim_get_current_win();local t1=a.nvim_get_current_tabpage();vim.cmd('vsplit');local second=a.nvim_get_current_win()
for _,w in ipairs({first,second,0,-1,999999})do
 for _,name in ipairs({'nvim_win_get_buf','nvim_win_get_cursor','nvim_win_get_height','nvim_win_get_width','nvim_win_get_position','nvim_win_get_tabpage','nvim_win_get_number','nvim_win_is_valid'})do call(name,w)end
 for _,pos in ipairs({{}, {1},{1,0},{2,3},{5,999},{0,0},{6,0},{1,-1},{1,2147483647},{1,2147483648},{'x',0},{1,1,1}})do call('nvim_win_set_cursor',w,pos);if a.nvim_win_is_valid(w)then call('nvim_win_get_cursor',w)end end
 for _,ns in ipairs({-2,-1,0,42,2147483648})do call('nvim_win_set_hl_ns',w,ns)end
end
for _,w in ipairs({first,second})do
 for _,v in ipairs({1,false,'한',{x={1,true}}})do call('nvim_win_set_var',w,'contract',v);call('nvim_win_get_var',w,'contract')end
 call('nvim_win_del_var',w,'contract');call('nvim_win_del_var',w,'missing');call('nvim_win_get_var',w,'missing')
 for _,n in ipairs({0,1,5,999,-1})do call('nvim_win_set_height',w,n);call('nvim_win_get_height',w);call('nvim_win_set_width',w,n);call('nvim_win_get_width',w)end
 call('nvim_win_call',w,function()return {a.nvim_get_current_win(),a.nvim_get_current_buf(),{answer=42}}end)
 call('nvim_win_call',w,function()error('window contract')end)
end
a.nvim_win_set_width(first,40);a.nvim_win_set_width(second,40)
for _,w in ipairs({first,second,0,-1,999999})do
 for _,opts in ipairs({{}, {start_row=0},{end_row=-1},{start_row=1,end_row=3},{start_row=3,end_row=1},{start_row=-99},{end_row=99},{start_vcol=1},{end_vcol=1},{start_row=0,start_vcol=-1},{end_row=0,end_vcol=-1},{start_row=0,start_vcol=0,end_row=0,end_vcol=2},{start_row=0,start_vcol=3,end_row=0,end_vcol=1},{max_height=0},{max_height=-1},{max_height=1},{max_height=100},{start_row=3,start_vcol=30,end_row=4,end_vcol=0},{start_row=0,start_vcol=2147483648},{end_row=0,end_vcol=2147483648}})do call('nvim_win_text_height',w,opts)end
end
record('fold and virtual line height',function()
 a.nvim_set_current_win(first);vim.wo.foldmethod='manual';vim.cmd('1,3fold')
 local ns=a.nvim_create_namespace('window-contract');a.nvim_buf_set_extmark(b,ns,3,0,{virt_lines={{{'one','Normal'}},{{'two','Normal'}}}})
 local r={a.nvim_win_text_height(first,{}),a.nvim_win_text_height(first,{start_row=1,end_row=4,max_height=3})}
 vim.cmd('normal! zE');a.nvim_buf_clear_namespace(b,ns,0,-1);return r
end)
for _,target in ipairs({b,0,-1,999999})do call('nvim_win_set_buf',first,target);call('nvim_win_get_buf',first)end
record('set buffer/autocmd restore',function()
 local other=a.nvim_create_buf(true,false);local events={};local group=a.nvim_create_augroup('window-contract',{clear=true})
 a.nvim_create_autocmd({'BufEnter','BufLeave'},{group=group,callback=function(ev)events[#events+1]={ev.event,ev.buf}end})
 a.nvim_set_current_win(second);a.nvim_win_set_buf(first,other);a.nvim_del_augroup_by_id(group)
 return {a.nvim_get_current_win()==second,a.nvim_win_get_buf(first)==other,events}
end)
vim.o.lines=40;vim.o.columns=120;vim.cmd('wincmd =')
local t2=a.nvim_open_tabpage(b,false,{after=0})
for _,t in ipairs({t1,t2,0,-1,999999})do
 for _,name in ipairs({'nvim_tabpage_list_wins','nvim_tabpage_get_win','nvim_tabpage_get_number','nvim_tabpage_is_valid'})do call(name,t)end
 for _,v in ipairs({1,false,'한',{x={1,true}}})do call('nvim_tabpage_set_var',t,'contract',v);call('nvim_tabpage_get_var',t,'contract')end
 call('nvim_tabpage_del_var',t,'contract');call('nvim_tabpage_get_var',t,'missing');call('nvim_tabpage_del_var',t,'missing')
 for _,w in ipairs({first,second,0,-1,999999,a.nvim_tabpage_get_win(t2)})do call('nvim_tabpage_set_win',t,w);if a.nvim_tabpage_is_valid(t)then call('nvim_tabpage_get_win',t)end end
end
for _,enter in ipairs({false,true})do for _,after in ipairs({-2,-1,0,1,999})do record('open tab '..#rows,function()
 local before=a.nvim_get_current_tabpage();local ok,t=pcall(a.nvim_open_tabpage,b,enter,{after=after})
 if not ok then return {false,t}end
 local r={true,a.nvim_tabpage_is_valid(t),a.nvim_tabpage_get_number(t),a.nvim_tabpage_list_wins(t),a.nvim_get_current_tabpage()==(enter and t or before)}
 a.nvim_set_current_tabpage(t);vim.cmd('tabclose!');return r
end)end end
for _,id in ipairs({-1,999999})do call('nvim_open_tabpage',id,false,{})end
record('window call close restoration',function()
 a.nvim_set_current_tabpage(t1);vim.cmd('split');local temp=a.nvim_get_current_win();a.nvim_set_current_win(first)
 local ok,value=pcall(a.nvim_win_call,temp,function()a.nvim_win_close(temp,true);return 42 end)
 return {ok,value,a.nvim_get_current_win()==first,a.nvim_win_is_valid(temp)}
end)
for _,hide in ipairs({false,true})do record('close/hide other tab '..tostring(hide),function()
 local current=a.nvim_get_current_tabpage();local t=a.nvim_open_tabpage(b,false,{});local w=a.nvim_tabpage_get_win(t)
 if hide then a.nvim_win_hide(w)else a.nvim_win_close(w,true)end
 return {a.nvim_win_is_valid(w),a.nvim_tabpage_is_valid(t),a.nvim_get_current_tabpage()==current}
end)end
record('open callback closes tab',function()
 local group=a.nvim_create_augroup('window-contract',{clear=true})
 a.nvim_create_autocmd('TabNewEntered',{group=group,callback=function()vim.cmd('tabclose!')end})
 local ok,t=pcall(a.nvim_open_tabpage,b,true,{})
 a.nvim_del_augroup_by_id(group);return {ok,t}
end)
local ffi=require('ffi')
ffi.cdef[[typedef struct WObj WObj;typedef struct{char*data;size_t size;} WString;typedef struct{size_t size,capacity;WObj *items;} WArray;struct WObj{int type;union{bool boolean;int64_t integer;double floating;WString string;WArray array;void *dict[3];int luaref;}data;};WArray api_window_fixture_tags(int);WArray api_window_fixture_cursor(int);WArray api_window_fixture_field_widths(int);void api_free_array(WArray);]]
local fixture=ffi.load(vim.env.REOVIM_API_SNAPSHOT)
local function result(ar)local r={};for i=0,tonumber(ar.size)-1 do local v=ar.items[i];if v.type==0 then r[#r+1]=vim.NIL elseif v.type==2 then r[#r+1]=tonumber(v.data.integer)elseif v.type==4 then r[#r+1]=ffi.string(v.data.string.data,v.data.string.size)else error('fixture tag '..tonumber(v.type))end end;ffi.C.api_free_array(ar);return r end
for _,t in ipairs(a.nvim_list_tabpages())do record('Native window tags '..t,function()return result(fixture.api_window_fixture_tags(t))end)end
record('Native field widths',function()return result(fixture.api_window_fixture_field_widths(first))end)
record('Native cursor tuple type',function()return result(fixture.api_window_fixture_cursor(first))end)
local function bytes(v)
 if type(v)=='string'then if v:find('stack traceback:',1,true)then v=v:gsub('at 0x%x+','at <address>')end;return {bytes=(v:gsub('.',function(c)return string.format('%02x',c:byte())end))}
 elseif type(v)=='table'then local r={};for k,x in pairs(v)do r[k]=bytes(x)end;return r end;return v
end
for _,row in ipairs(rows)do row[3]=bytes(row[3])end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
