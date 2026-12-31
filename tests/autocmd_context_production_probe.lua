local ffi=require('ffi')
ffi.cdef[[typedef struct ContextObj ContextObj;typedef struct{char*data;size_t size;}ContextString;typedef struct{size_t size,capacity;ContextObj*items;}ContextArray;struct ContextObj{int type;union{bool boolean;int64_t integer;double floating;ContextString string;ContextArray array;void*dict[3];int luaref;}data;};ContextArray reovim_autocmd_context_snapshot(void);void api_free_array(ContextArray);void reovim_autocmd_context_grid(void);void reovim_autocmd_context_defer_fixture(int,int,int);int event_name2nr(const char*,char**);]]
local lib=ffi.load(os.getenv('REOVIM_CONTEXT_LIBRARY'))
local function object(o)if o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size)elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t end;error('kind '..o.type)end
local function native()local a=lib.reovim_autocmd_context_snapshot();local t={};for i=0,tonumber(a.size)-1 do t[#t+1]=object(a.items[i])end;ffi.C.api_free_array(a);return t end
local rows={};local group=vim.api.nvim_create_augroup('context-production',{clear=true})
local function clean(v)if type(v)=='function'then return '<callback>'elseif type(v)=='table'then local t={};for k,x in pairs(v)do t[k]=clean(x)end;return t end;return v end
local function record(label,fn)local ok,value=pcall(fn);rows[#rows+1]={label,ok,clean(value),vim.v.errmsg};vim.v.errmsg=''end
local function state()return {vim.api.nvim_get_current_buf(),vim.api.nvim_get_current_win(),vim.api.nvim_get_current_tabpage(),vim.fn.getcwd(),vim.wo.foldmethod,vim.api.nvim_win_get_cursor(0),vim.fn.winsaveview(),native()}end
local base=vim.api.nvim_get_current_buf();vim.api.nvim_buf_set_lines(base,0,-1,false,{'base','two','three'});local basewin=vim.api.nvim_get_current_win();local hidden=vim.api.nvim_create_buf(true,false);vim.api.nvim_buf_set_lines(hidden,0,-1,false,{'hidden','two'})
for _,target in ipairs({'current','visible','hidden'})do for _,action in ipairs({'plain','cursor','variables','lcd','split','new-tab','switch-buffer','error','grid','delete-saved-window'})do
 record(target..' '..action,function()
  vim.api.nvim_set_current_buf(base);local savedwin=vim.api.nvim_get_current_win();local targetbuf=target=='current'and base or hidden
  if target=='visible'then vim.cmd('split');vim.api.nvim_set_current_buf(hidden);vim.api.nvim_set_current_win(savedwin)end
  local before=state();local inside;local ok,result=pcall(vim.api.nvim_buf_call,targetbuf,function()
   inside=state()
   if action=='cursor'then vim.api.nvim_win_set_cursor(0,{2,1})
   elseif action=='variables'then vim.w.context_value='temporary'
   elseif action=='lcd'then vim.cmd('lcd '..vim.fn.fnameescape(vim.env.TMPDIR or '/tmp'))
   elseif action=='split'then vim.cmd('split')
   elseif action=='new-tab'then vim.cmd('tabnew')
   elseif action=='switch-buffer'then vim.api.nvim_set_current_buf(base)
   elseif action=='error'then error('context contract error')
   elseif action=='grid'then lib.reovim_autocmd_context_grid()
   elseif action=='delete-saved-window'and target=='hidden'and #vim.api.nvim_tabpage_list_wins(0)>1 then vim.api.nvim_win_close(savedwin,true)end
   return state()
  end)
  local after=state();local tempvars=pcall(vim.api.nvim_win_get_var,inside[2],'context_value')
  while #vim.api.nvim_list_tabpages()>1 do vim.cmd('tabclose!')end
  while #vim.api.nvim_tabpage_list_wins(0)>1 do vim.cmd('close!')end
  vim.api.nvim_set_current_buf(base);vim.cmd('cd '..vim.fn.fnameescape(vim.env.XDG_CONFIG_HOME..'/..'));return {before,inside,ok,result,after,tempvars,state()}
 end)
end end
for _,depth in ipairs({1,2,8,10,16})do record('nested '..depth,function()
 local buffers={};for i=1,depth do local b=vim.api.nvim_create_buf(true,false);vim.api.nvim_buf_set_lines(b,0,-1,false,{tostring(i)});buffers[i]=b end
 local seen={};local function nest(i)vim.api.nvim_buf_call(buffers[i],function()seen[#seen+1]=state();if i<depth then nest(i+1)end;seen[#seen+1]=state()end)end
 local before=state();nest(1);local after=state();for _,b in ipairs(buffers)do vim.api.nvim_buf_delete(b,{force=true})end;return {before,seen,after,native()}
end)end
record('visual area',function()vim.api.nvim_set_current_buf(base);vim.api.nvim_win_set_cursor(0,{2,1});vim.cmd('normal! v');local before=state();local inside;vim.api.nvim_buf_call(hidden,function()inside=state();vim.api.nvim_buf_set_lines(base,0,-1,false,{'one'})end);local after=state();vim.cmd('normal! \27');return {before,inside,after}end)
for _,arg in ipairs({'User fixture','<nomodeline> User fixture','Unknown fixture'})do for _,action in ipairs({'plain','delete','error'})do record('doautoall '..arg..' '..action,function()
 vim.api.nvim_clear_autocmds({group=group});vim.g.context_trace={};vim.api.nvim_create_autocmd('User',{group=group,pattern='*',callback=function(a)local t=vim.g.context_trace;t[#t+1]={a.buf,a.file};vim.g.context_trace=t;if action=='delete'and a.buf~=base then vim.api.nvim_buf_delete(a.buf,{force=true})elseif action=='error'then error('doautoall contract error')end end})
 local before=state();local ok,result=pcall(vim.fn.execute,'doautoall '..arg);local after=state();if not vim.api.nvim_buf_is_valid(hidden)then hidden=vim.api.nvim_create_buf(true,false);vim.api.nvim_buf_set_lines(hidden,0,-1,false,{'hidden'})end;return {before,ok,result,after,vim.g.context_trace}
end)end end
record('deferred data and v:event',function()
 vim.api.nvim_clear_autocmds({group=group});local trace={};vim.api.nvim_create_autocmd('User',{group=group,pattern='*',callback=function(a)local ok,error=pcall(vim.cmd,'let v:event.record = 99');trace[#trace+1]={a.file,a.match,a.buf,a.data,vim.deepcopy(vim.v.event),ok,error,state()}end})
 local event=ffi.C.event_name2nr('User',ffi.new('char*[1]'));for kind=0,11 do lib.reovim_autocmd_context_defer_fixture(event,hidden,kind)end;local before=state();local waited=vim.wait(1000,function()return #trace==12 end);return {before,waited,trace,state(),vim.deepcopy(vim.v.event)}
end)
record('deleted deferred buffer',function()
 local b=vim.api.nvim_create_buf(true,false);vim.api.nvim_buf_set_lines(b,0,-1,false,{'delete'});local event=ffi.C.event_name2nr('User',ffi.new('char*[1]'));lib.reovim_autocmd_context_defer_fixture(event,b,1);vim.api.nvim_buf_delete(b,{force=true});local n=0;vim.schedule(function()n=n+1 end);local waited=vim.wait(1000,function()return n==1 end);return {waited,state(),vim.deepcopy(vim.v.event)}
end)
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
