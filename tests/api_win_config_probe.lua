-- API function contracts without UI attachment or a typing/redraw loop.
local a,rows=vim.api,{}
vim.o.swapfile=false;vim.o.lines=40;vim.o.columns=120
local b=a.nvim_create_buf(true,false);a.nvim_set_current_buf(b)
a.nvim_buf_set_lines(b,0,-1,true,{'alpha','한🙂','tail'})
local root=a.nvim_get_current_win()
local function record(name,fn)local ok,v=pcall(fn);rows[#rows+1]={name,ok,v==nil and vim.NIL or v}end
local function attempt(fn)local ok,v=pcall(fn);return {ok,v==nil and vim.NIL or v}end
local function copy(x)return vim.deepcopy(x)end
local function close(w)if w and a.nvim_win_is_valid(w)then a.nvim_win_close(w,true)end;a.nvim_set_current_win(root)end
local base={relative='editor',row=1,col=2,width=12,height=4}
local cases={ {},{relative='editor'},{width=0},{height=-1},{row=1},{col=2},{bufpos={1,0}},
 {relative='bad'},{anchor='bad'},{split='bad'},{style='bad'},{win=-1},{win=999999},
 {external=true},{relative='editor',external=true},{relative='editor',split='left'},
 {relative='editor',vertical=false},{zindex=0},{zindex=-1},{zindex=2147483648},
 {focusable=false},{mouse=false},{fixed=true},{hide=true},{noautocmd=true},
 {_cmdline_offset=0},{_cmdline_offset=2147483648},
 {relative='cursor'},{relative='mouse'},{relative='win',win=root},{relative='win',win=999999},
 {relative='win',win=root,bufpos={0,0}},{bufpos={}},{bufpos={1}},{bufpos={1,2,3}},
 {bufpos={'x',0}},{bufpos={2147483648,2147483648}},{anchor='nw'},{anchor='SE'},
 {row=-2.5,col=0.5},{title='hello'},{footer='footer'},{title='한🙂'},
 {title='a\000b'},{footer='a\000b'},{title=''},{title={}},{title={{'a','Normal'},{'한','Error'}}},
 {title={{'a',{'Normal','Error'}}}},{title={42}},{title={{}}},{title={{42}}},
 {title_pos='center'},{title_pos='bad'},{footer_pos='right'},
 {title='hello',title_pos='right'},{footer='footer',footer_pos='center'},
 {border='none'},{border=''},{border='single'},{border='double'},{border='rounded'},
 {border='solid'},{border='shadow'},{border='bold'},{border='bad'},{border=42},
 {border={}},{border={'x'}},{border={'x','y'}},{border={'x','y','z'}},
 {border={'','','',''}},{border={'x','','x',''}},{border={'🙂'}},{border={'ab'}},
 {border={{'x','Normal'}}},{border={{'x',1}}},{border={{'x',false}}},
 {border={{'x','Normal','Error'}}},{border={42}},{border={{}}},
}
for _,delta in ipairs(cases)do
 record('open '..#rows,function()
  local config=copy(base);for k,v in pairs(delta)do config[k]=v end
  local ok,w=pcall(a.nvim_open_win,b,false,config)
  if not ok then return {false,w}end
  local out={true,a.nvim_win_get_config(w),a.nvim_win_get_buf(w),a.nvim_get_current_win()==root}
  close(w);return out
 end)
end
for _,delta in ipairs(cases)do
 record('set '..#rows,function()
  local seed=copy(base);seed.border='single';seed.title='old';seed.footer='old footer'
  local w=a.nvim_open_win(b,false,seed)
  local result=attempt(function()a.nvim_win_set_config(w,delta)end)
  local out={result,a.nvim_win_get_config(w),a.nvim_get_current_win()==root}
  close(w);return out
 end)
end
for _,id in ipairs({0,-1,999999})do
 record('get invalid '..id,function()return attempt(function()return a.nvim_win_get_config(id)end)end)
 record('set invalid '..id,function()return attempt(function()return a.nvim_win_set_config(id,{})end)end)
end
for _,border in ipairs({'none','single','double','rounded','solid','shadow','bold','a,b,c,d,e,f,g,h','a,b','🙂,x,x,x,x,x,x,x'})do
 record('winborder '..border,function()
  local result=attempt(function()vim.o.winborder=border end)
  local w=a.nvim_open_win(b,false,base);local config=a.nvim_win_get_config(w);close(w);vim.o.winborder='none'
  return {result,config}
 end)
end
for _,split in ipairs({'left','right','above','below'})do for _,enter in ipairs({false,true})do
 record('split open '..split..tostring(enter),function()
  local w=a.nvim_open_win(b,enter,{split=split,win=root,width=14,height=5})
  local out={a.nvim_win_get_config(w),a.nvim_get_current_win()==(enter and w or root),a.nvim_win_get_buf(w)}
  close(w);return out
 end)
 end
 for _,relative in ipairs({'editor','win'})do record('split float split '..split..relative,function()
  local w=a.nvim_open_win(b,false,{split=split,win=root})
  a.nvim_win_set_config(w,{relative=relative,win=root,row=1,col=2,width=13,height=4,border='single',title='moving'})
  local float=a.nvim_win_get_config(w)
  local result=attempt(function()a.nvim_win_set_config(w,{relative='',split=split,win=root,width=16,height=6})end)
  local out={float,result,a.nvim_win_get_config(w),a.nvim_get_current_win()==root};close(w);return out
 end)end
 record('split self '..split,function()
  local w=a.nvim_open_win(b,false,{split=split,win=root})
  local out={attempt(function()a.nvim_win_set_config(w,{split=split,win=w})end),a.nvim_win_get_config(w)}
  close(w);return out
 end)
end
for _,enter in ipairs({false,true})do for _,noauto in ipairs({false,true})do
 record('autocmd '..tostring(enter)..tostring(noauto),function()
  local events={};local g=a.nvim_create_augroup('api-config-contract',{clear=true})
  a.nvim_create_autocmd({'WinNew','WinEnter','WinLeave','BufEnter','BufLeave'},{group=g,callback=function(ev)events[#events+1]=ev.event end})
  local cfg=copy(base);cfg.noautocmd=noauto
  local w=a.nvim_open_win(b,enter,cfg);a.nvim_del_augroup_by_id(g)
  local out={events,a.nvim_win_get_config(w),a.nvim_get_current_win()==(enter and w or root)};close(w);return out
 end)
end end
for _,event in ipairs({'WinNew','WinEnter','BufEnter'})do
 record('callback close '..event,function()
  local g=a.nvim_create_augroup('api-config-contract',{clear=true})
  a.nvim_create_autocmd(event,{group=g,once=true,callback=function()
   local w=a.nvim_get_current_win();if event=='WinNew'then for _,candidate in ipairs(a.nvim_list_wins())do if candidate~=root then w=candidate;break end end end;if w~=root then close(w)end
  end})
  local out=attempt(function()return a.nvim_open_win(b,true,base)end)
  a.nvim_del_augroup_by_id(g)
  for _,w in ipairs(a.nvim_list_wins())do if w~=root then close(w)end end
  return {out,a.nvim_get_current_win()==root}
 end)
end
record('move other tab',function()
 local t=a.nvim_open_tabpage(b,false,{});local parent=a.nvim_tabpage_get_win(t)
 local w=a.nvim_open_win(b,false,base)
 local result=attempt(function()a.nvim_win_set_config(w,{relative='win',win=parent,row=0,col=0})end)
 local out={result,a.nvim_win_get_config(w),a.nvim_win_get_tabpage(w)==t,a.nvim_get_current_win()==root}
 close(w);a.nvim_set_current_tabpage(t);vim.cmd('tabclose!');a.nvim_set_current_win(root);return out
end)
local ffi=require('ffi')
ffi.cdef[[typedef struct CObj CObj;typedef struct{char*data;size_t size;} CString;typedef struct{size_t size,capacity;CObj *items;} CArray;struct CObj{int type;union{bool boolean;int64_t integer;double floating;CString string;CArray array;void *dict[3];int luaref;}data;};CArray api_win_config_fixture_snapshot(int);void api_free_array(CArray);]]
local fixture=ffi.load(vim.env.REOVIM_API_SNAPSHOT)
local function snapshot(w)
 local ar=fixture.api_win_config_fixture_snapshot(w);local out={}
 for i=0,tonumber(ar.size)-1 do local v=ar.items[i]
  if v.type==1 then out[#out+1]=v.data.boolean
  elseif v.type==2 then out[#out+1]=tonumber(v.data.integer)
  elseif v.type==4 then out[#out+1]=ffi.string(v.data.string.data,v.data.string.size)
  else error('Native type '..tonumber(v.type))end
 end
 ffi.C.api_free_array(ar);return out
end
for _,border in ipairs({'single','shadow','bold',{'x'},{'','','',''}})do
 for _,text in ipairs({'ASCII','한🙂','a\000b',{{'a','Normal'},{'한','Error'}}})do
  record('Native border/text '..#rows,function()
   local cfg=copy(base);cfg.border=border;cfg.title=text;cfg.footer=text
   local w=a.nvim_open_win(b,false,cfg);local out=snapshot(w);close(w);return out
  end)
 end
end
local function bytes(v)
 if type(v)=='string'then return {bytes=(v:gsub('.',function(c)return string.format('%02x',c:byte())end))}
 elseif type(v)=='table'then local r={};for k,x in pairs(v)do r[k]=bytes(x)end;return r end;return v
end
for _,row in ipairs(rows)do row[3]=bytes(row[3])end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
