-- Function contracts only: no attached UI, redraw loop, timing or E2E claim.
local a, rows = vim.api, {}
vim.o.swapfile=false
local function record(name, fn)
 local trace=assert(io.open(vim.env.REOVIM_TRACE,"a"));trace:write(name,"\n");trace:close()
 local ok,v=pcall(fn); rows[#rows+1]={name,ok,v==nil and vim.NIL or v}
end
local function call(name,...)
 local args={...};record(name..' '..#rows,function()
 local ok,v=pcall(a[name],unpack(args));return {ok,v==nil and vim.NIL or v}
 end)
end
for _,s in ipairs({'','ASCII','한🙂','é','\t','a\000b','مرحبا','👨‍👩‍👧‍👦'}) do
 call('nvim_strwidth',s);if not s:find('\000',1,true) then call('nvim_replace_termcodes',s,true,true,true) end
end
for _,s in ipairs({'<CR>','<BS>','<Esc>','<C-a>','<lt>','<bad>'}) do
 for _,x in ipairs({false,true}) do for _,y in ipairs({false,true}) do call('nvim_replace_termcodes',s,x,y,true) end end
end
call('nvim__id',{x={true,1,'한'}});call('nvim__id_array',{1,true,'x'});call('nvim__id_dict',{a=1,b='x'});call('nvim__id_float',1.25)
for _,s in ipairs({'red','Blue','bogus','', '#123456'}) do call('nvim_get_color_by_name',s) end
record('color map',function() local m=a.nvim_get_color_map();return {m.Red,m.Blue,m.Black} end)
call('nvim_exec_lua','return ...',{1,'x'});call('nvim_exec_lua','error("contract")',{});call('nvim__exec_lua_fast','return 31',{})
call('nvim_get_mode');call('nvim_list_uis');call('nvim__get_lib_dir')
call('nvim_get_current_line');call('nvim_set_current_line','한🙂');call('nvim_get_current_line');call('nvim_set_current_line','x\ny');call('nvim_del_current_line');call('nvim_get_current_line')
for _,v in ipairs({42,'x',{a={1,true}},false}) do call('nvim_set_var','api_contract',v);call('nvim_get_var','api_contract') end
call('nvim_del_var','api_contract');call('nvim_get_var','api_contract');call('nvim_del_var','missing_contract')
call('nvim_get_vvar','version');call('nvim_get_vvar','missing_contract');call('nvim_set_vvar','errmsg','contract');call('nvim_get_vvar','errmsg');call('nvim_set_vvar','version',1)
local ns=a.nvim_create_namespace('vim-api-contract')
for _,opts in ipairs({{fg='#123456',bg='#654321',bold=true},{link='ErrorMsg'},{fg='bad'}, {underline=true,default=true}}) do call('nvim_set_hl',ns,'ApiContract',opts) end
for _,opts in ipairs({{name='ApiContract'},{name='ApiContract',link=false},{name='missing',create=false},{id=-1},{name='ApiContract',id=1},{}}) do call('nvim_get_hl',ns,opts) end
call('nvim_get_hl_id_by_name','ApiContract');call('nvim_get_hl_ns',{});call('nvim_get_hl_ns',{winid=-1});call('nvim_set_hl_ns',ns);call('nvim_get_hl_ns',{});call('nvim_set_hl_ns',0);call('nvim_set_hl_ns_fast',0)
for _,mode in ipairs({'n','i','bad'}) do call('nvim_set_keymap',mode,'Q','j',{silent=true});call('nvim_get_keymap',mode);call('nvim_del_keymap',mode,'Q') end
call('nvim_set_keymap','n','x','',{bogus=true});call('nvim_del_keymap','n','missing_contract')
record('lists/current',function() return {a.nvim_list_bufs(),a.nvim_list_wins(),a.nvim_list_tabpages(),a.nvim_get_current_buf(),a.nvim_get_current_win(),a.nvim_get_current_tabpage()} end)
for _,n in ipairs({-1,0,999999}) do call('nvim_set_current_buf',n);call('nvim_set_current_win',n);call('nvim_set_current_tabpage',n) end
for _,listed in ipairs({false,true}) do for _,scratch in ipairs({false,true}) do record('create buffer',function()
 local b=a.nvim_create_buf(listed,scratch);local r={a.nvim_buf_is_valid(b),a.nvim_get_option_value('buflisted',{buf=b}),a.nvim_get_option_value('buftype',{buf=b}),a.nvim_get_option_value('swapfile',{buf=b}),a.nvim_get_option_value('modeline',{buf=b})};a.nvim_buf_delete(b,{force=true});return r
end) end end
call('nvim_set_current_dir',vim.env.REOVIM_FIXTURE);record('cwd',function() return vim.fn.getcwd()==vim.env.REOVIM_FIXTURE end);call('nvim_set_current_dir',vim.env.REOVIM_FIXTURE..'/missing')
for _,pat in ipairs({'doc/api.txt','missing_contract','lua/vim/lsp.lua'}) do call('nvim_get_runtime_file',pat,false);call('nvim_get_runtime_file',pat,true) end
call('nvim_list_runtime_paths');record('runtime inspect',function() local t=a.nvim__runtime_inspect();return #t end)
for _,opts in ipairs({{}, {is_lua=true},{do_source=false},{is_lua=true,do_source=false}}) do call('nvim__get_runtime',{'missing_contract'},true,opts) end
for _,opts in ipairs({{}, {types={'regs'}},{types={'jumps','bufs','gvars'}},{types={'bad'}},{types={1}}}) do record('context',function()
 local ok,t=pcall(a.nvim_get_context,opts);if not ok then return {false,t} end
 local keys={};for k in pairs(t) do keys[#keys+1]=k end;table.sort(keys);return {true,keys}
end) end
call('nvim_load_context',{});call('nvim_load_context',{bad=1})
for _,id in ipairs({-1,0,999999}) do call('nvim_get_chan_info',id);call('nvim__chan_set_detach',id,true);call('nvim_chan_send',id,'x') end
record('list channels',function()local t=a.nvim_list_chans();local r={};for _,v in ipairs(t) do r[#r+1]={v.id,v.stream,v.mode} end;return r end)
local ffi=require('ffi')
ffi.cdef[[typedef struct VObj VObj;typedef struct{char *data;size_t size;} VString;typedef struct{size_t size,capacity;VObj *items;} VArray;typedef struct VPair VPair;typedef struct{size_t size,capacity;VPair *items;} VDict;
struct VObj{int type;union{bool boolean;int64_t integer;double floating;VString string;VArray array;VDict dict;int luaref;}data;};
void api_vim_fixture_write(uint64_t,const char *,size_t);VArray api_vim_fixture_runtime(bool);VArray api_vim_fixture_metadata(uint64_t);VArray api_vim_fixture_remote(uint64_t,bool);void api_free_array(VArray);]]
local fixture=ffi.load(vim.env.REOVIM_API_SNAPSHOT)
local function remote_values(array)
 local out={};for i=0,tonumber(array.size)-1 do local o=array.items[i];if o.type==1 then out[#out+1]=o.data.boolean else out[#out+1]=o.type==0 and vim.NIL or o.type==1 and o.data.boolean or o.type==4 and ffi.string(o.data.string.data,o.data.string.size) or tonumber(o.data.integer)end end
 ffi.C.api_free_array(array);return out
end
for _,all in ipairs({false,true})do record('runtime callback '..tostring(all),function()return remote_values(fixture.api_vim_fixture_runtime(all))end)end
for _,id in ipairs({0,7,999999,2147483648})do record('api metadata '..id,function()return remote_values(fixture.api_vim_fixture_metadata(id))end)end
for _,id in ipairs({0,1,2,999999})do for _,major in ipairs({false,true})do record('remote client/detach '..id..tostring(major),function()return remote_values(fixture.api_vim_fixture_remote(id,major))end)end end
record('stats',function()local t=a.nvim__stats();return {type(t.fsync),type(t.redraw),type(t.arena_alloc_count),type(t.ts_query_parse_count)} end)
call('nvim_set_client_info','api-contract',{},'remote',{},{});call('nvim_set_client_info','api-contract',{major=1},'bad',{}, {})
for _,pid in ipairs({-1,0,2147483647}) do call('nvim_get_proc',pid);call('nvim_get_proc_children',pid) end
for _,mark in ipairs({'','aa','a','A','0','!'}) do call('nvim_get_mark',mark,{});call('nvim_del_mark',mark) end
record('global mark',function()vim.cmd('normal! mA');return {a.nvim_get_mark('A',{}),a.nvim_del_mark('A'),a.nvim_del_mark('A')} end)
for _,fmt in ipairs({'plain','%f','%l:%c','%#ErrorMsg#X%*','%1*X%*','%{1+2}','%!'}) do
 for _,opts in ipairs({{}, {maxwidth=2,fillchar='-'},{highlights=true},{use_tabline=true},{use_winbar=true},{use_statuscol_lnum=1},{winid=-1},{fillchar='ab'},{maxwidth=-1}}) do call('nvim_eval_statusline',fmt,opts) end
end
for _,opts in ipairs({{}, {flush=false},{flush=false,valid=true},{flush=false,range={0,1}},{flush=false,range={-1,-1}},{flush=false,range={1}},{flush=false,win=-1},{flush=false,win=0,buf=0},{flush=false,statusline=true,winbar=true,statuscolumn=true,tabline=true}}) do call('nvim__redraw',opts) end
for _,opts in ipairs({{}, {info='contract'},{bad=1}}) do call('nvim__complete_set',0,opts) end
call('nvim_select_popupmenu_item',-1,false,false,{});call('nvim_select_popupmenu_item',0,true,true,{})
for _,pos in ipairs({{0,0,0},{1,-1,0},{99,0,0},{1,0,0}}) do call('nvim__inspect_cell',unpack(pos)) end
call('nvim__screenshot',vim.env.REOVIM_FIXTURE..'/screen.png');call('nvim__invalidate_glyph_cache');call('nvim__unpack','x');call('nvim__unpack','')
for _,chunks in ipairs({{},{{'hello'}},{{'x','ErrorMsg'}},{{'x','bad_group'}},{{1}}, {true}}) do
 for _,opts in ipairs({{}, {err=true},{verbose=true},{_truncate=true},{kind='progress',title='test',status='success',percent=100},{kind='progress',percent=101},{kind='bad'},{bad=true}}) do call('nvim_echo',chunks,false,opts) end
end
for _,phase in ipairs({-2,0,4}) do call('nvim_paste','x',false,phase) end
record('paste/put',function()
 a.nvim_buf_set_lines(0,0,-1,true,{'abc'});a.nvim_win_set_cursor(0,{1,0});local r={a.nvim_paste('X\r\nY',true,-1),a.nvim_buf_get_lines(0,0,-1,true)}
 a.nvim_put({'한','two'},'l',true,false);r[#r+1]=a.nvim_buf_get_lines(0,0,-1,true);return r
end)
call('nvim_put',{'x'},'bad',false,false);call('nvim_put',{1},'l',false,false)
record('cancel paste',function() local save=vim.paste;vim.paste=function()return false end;local r={a.nvim_paste('x',false,1),a.nvim_paste('y',false,2),a.nvim_paste('z',false,3)};vim.paste=save;return r end)
record('terminal lifecycle',function()
 local b=a.nvim_create_buf(false,true);local ch=a.nvim_open_term(b,{force_crlf=false});a.nvim_chan_send(ch,'hi\n');local v={ch>0,a.nvim_get_chan_info(ch).mode,a.nvim_get_chan_info(ch).buffer==b};a.nvim_buf_delete(b,{force=true});return v
end)
record('terminal callback/lifetime',function()
 local b=a.nvim_create_buf(false,true);local observed={}
 local ch=a.nvim_open_term(b,{on_input=function(event,id,buf,text)
  local ok,err=pcall(a.nvim_buf_set_lines,b,0,-1,true,{'blocked'})
  observed[#observed+1]={event,id>0,buf==b,text,ok,err}
 end})
 local text='x\000한';fixture.api_vim_fixture_write(ch,text,#text)
 a.nvim_buf_set_lines(0,0,-1,true,{'unlocked'})
 a.nvim_buf_delete(b,{force=true});return {observed,a.nvim_get_current_line()}
end)
call('nvim_open_term',-1,{});call('nvim_open_term',0,{bad=true})
for _,args in ipairs({{'bad','press','',0,0,0},{'left','bad','',0,0,0},{'left','press','?',0,0,0},{'wheel','up','',99,0,0}}) do call('nvim_input_mouse',unpack(args)) end
call('nvim_input','');call('nvim_feedkeys','','n',false)
-- Glyph ownership: standalone combining, VS16/ZWJ, bounded long clusters and Arabic policy.
for _,arabic in ipairs({false,true})do for _,bidi in ipairs({false,true})do
 vim.o.arabicshape=arabic;vim.o.termbidi=bidi
 for _,fill in ipairs({'',' ','a','한','🙂','́','á','❤️','👩‍💻','لا',string.rep('́',20),string.char(255),string.char(0xc2),'a\000b'})do
  for _,width in ipairs({0,1,4,12})do call('nvim_eval_statusline','x',{fillchar=fill,maxwidth=width})end
 end
end end
vim.o.arabicshape=true;vim.o.termbidi=false
local function safe(v)
 if type(v)=='function' then return {lua_callback=true} end
 if type(v)=='string' then
  v=v:gsub('/build/baseline/lib/nvim','/build/<binary>/lib/nvim'):gsub('/build/reovim/lib/nvim','/build/<binary>/lib/nvim')
  if v:find('stack traceback:',1,true) then v=v:gsub('0x%x+','<address>') end
  local path=vim.env.REOVIM_FIXTURE;local start,stop=v:find(path,1,true)
  if start then v=v:sub(1,start-1)..'<fixture>'..v:sub(stop+1) end
  return {bytes_hex=v:gsub('.',function(c)return string.format('%02x',c:byte())end)}
 end
 if type(v)~='table' then return v end
 if v[true]~=nil then return {api_tag=v[true],api_payload=safe(v[false])} end
 local out={};for k,item in pairs(v)do out[k]=safe(item)end;return out
end
rows=safe(rows)
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
