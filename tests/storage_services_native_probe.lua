-- Function-level notifications, callback reentry and swap metadata fixtures.
local ffi=require('ffi')
ffi.cdef[[
extern void *curbuf;extern bool cmdpreview;extern int msg_silent;
int ml_replace(int,char*,bool);void buf_inc_changedtick(void*);
bool buf_updates_active(void*);void buf_updates_send_changes(void*,int,int64_t,int64_t);
void buf_updates_send_splice(void*,int,int,int64_t,int,int,int64_t,int,int,int64_t);
void buf_updates_changedtick(void*);void buf_updates_unload(void*,bool);
void ml_open_file(void*);void ml_setname(void*);void ml_timestamp(void*);
void ml_upd_block0(void*,int);void ml_setflags(void*);void ml_preserve(void*,bool,bool);
void ml_sync_all(int,int,bool);void ml_close(void*,bool);
]]
vim.bo.swapfile=false
local events={}
local function record(name,...)
 events[#events+1]={name,args={...}}
end
vim.api.nvim_buf_set_lines(0,0,-1,true,{'first 한🙂','second'})
local added=false
assert(vim.api.nvim_buf_attach(0,false,{
 utf_sizes=true,
 on_lines=function(...)
  record('persistent-lines',...)
  vim.api.nvim_win_set_cursor(0,{2,1})
  if not added then
   added=true
   assert(vim.api.nvim_buf_attach(0,false,{preview=true,on_lines=function(...)record('added-lines',...)end,on_reload=function(...)record('added-reload',...)end,on_detach=function(...)record('added-detach',...)end}))
  end
 end,
 on_bytes=function(...)record('persistent-bytes',...)end,
 on_changedtick=function(...)record('persistent-tick',...)end,
 on_reload=function(...)record('persistent-reload',...)end,
 on_detach=function(...)record('persistent-detach',...)end,
}))
assert(vim.api.nvim_buf_attach(0,false,{on_lines=function(...)record('once-lines',...);return true end,on_detach=function(...)record('once-detach',...)end}))
assert(ffi.C.buf_updates_active(ffi.C.curbuf))
vim.api.nvim_win_set_cursor(0,{1,0})
assert(ffi.C.ml_replace(1,ffi.cast('char*','new 漢字🙂'),true)==1)
ffi.C.buf_inc_changedtick(ffi.C.curbuf)
ffi.C.buf_updates_send_changes(ffi.C.curbuf,1,1,1)
assert(vim.deep_equal(vim.api.nvim_win_get_cursor(0),{1,0}),'TEXTLOCK cursor restore')
ffi.C.buf_updates_send_splice(ffi.C.curbuf,0,0,0,0,7,7,0,14,14)
ffi.C.buf_updates_changedtick(ffi.C.curbuf)
ffi.C.cmdpreview=true
ffi.C.buf_updates_send_changes(ffi.C.curbuf,2,1,1)
ffi.C.buf_updates_send_splice(ffi.C.curbuf,1,0,14,0,1,1,0,2,2)
ffi.C.buf_updates_changedtick(ffi.C.curbuf)
ffi.C.cmdpreview=false
ffi.C.buf_updates_unload(ffi.C.curbuf,true)
assert(ffi.C.buf_updates_active(ffi.C.curbuf))
ffi.C.buf_updates_unload(ffi.C.curbuf,false)
assert(not ffi.C.buf_updates_active(ffi.C.curbuf))
-- No buffer RPC channel is attached in this fixture; Lua callbacks are exercised directly.
local swaps={}
local directory=vim.fn.tempname();vim.fn.mkdir(directory,'p')
vim.o.directory=directory;vim.o.updatecount=50
local swap_buffer=vim.api.nvim_create_buf(true,false)
vim.api.nvim_set_current_buf(swap_buffer)
vim.bo.swapfile=true
vim.api.nvim_buf_set_lines(0,0,-1,true,{'swap fixture 한글🙂'})
ffi.C.msg_silent=ffi.C.msg_silent+1
for _,format in ipairs({'unix','dos','mac'}) do
 local name=directory..'/source-'..format
 vim.api.nvim_buf_set_name(0,name)
 vim.bo.fileformat=format;vim.bo.fileencoding='utf-8'
 ffi.C.ml_open_file(ffi.C.curbuf);ffi.C.ml_setname(ffi.C.curbuf);ffi.C.ml_timestamp(ffi.C.curbuf)
 ffi.C.ml_setflags(ffi.C.curbuf)
 ffi.C.ml_preserve(ffi.C.curbuf,false,false);ffi.C.ml_sync_all(0,0,false)
 local file=vim.fn.swapname(vim.api.nvim_get_current_buf());assert(file~='')
 local handle=assert(io.open(file,'rb'));local header=handle:read(1024);handle:close()
 assert(#header==1024 and header:sub(1,2)=='b0')
 -- Filename/OS identifiers vary per run. Compare deterministic trailer flags/encoding.
 swaps[#swaps+1]={format=format,flags=header:byte(1007),encoding=header:sub(1000,1005)}
end
ffi.C.ml_close(ffi.C.curbuf,true)
ffi.C.msg_silent=ffi.C.msg_silent-1
vim.fn.delete(directory,'rf')
io.write(vim.json.encode({events=events,swaps=swaps})..'\n')
