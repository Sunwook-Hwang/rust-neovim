-- Swap discovery and recovery production functions; filesystem/API setup is untimed.
local ffi=require('ffi')
ffi.cdef[[
extern void *curbuf;extern int msg_silent;
void ml_open_file(void*);void ml_preserve(void*,bool,bool);void ml_sync_all(int,int,bool);void ml_close(void*,bool);void ml_recover(bool);
int recover_names(char*,bool,void*,int,char**);int resolve_symlink(const char*,char*);void xfree(void*);
]]
local directory=assert(os.getenv('STORAGE_PROBE_DIR'));vim.o.directory=directory;vim.o.updatecount=50
local records={}
ffi.C.msg_silent=ffi.C.msg_silent+1
for _,count in ipairs({1,33,1025}) do
 local buffer=vim.api.nvim_create_buf(true,false);vim.api.nvim_set_current_buf(buffer)
 local name=directory..'/source'..count
 local file=assert(io.open(name,'wb'));file:write('original\n');file:close()
 vim.api.nvim_buf_set_name(buffer,name);vim.bo.swapfile=true
 local expected={};for i=1,count do expected[i]='recovery '..i..' 한글🙂' end
 vim.api.nvim_buf_set_lines(buffer,0,-1,true,expected)
 ffi.C.ml_open_file(ffi.C.curbuf);ffi.C.ml_preserve(ffi.C.curbuf,false,false);ffi.C.ml_sync_all(0,0,false)
 local swap=vim.fn.swapname(buffer);assert(swap~='')
 local metadata=vim.fn.swapinfo(swap);assert(metadata.error==nil and metadata.version~=nil)
 local copy=directory..'/fixture'..count..'.swp'
 local source=assert(io.open(swap,'rb'));local bytes=source:read('*a');source:close();local dest=assert(io.open(copy,'wb'));dest:write(bytes);dest:close()
 local found=ffi.C.recover_names(ffi.cast('char*',name),false,nil,0,nil);assert(found==0) -- Own current swap is excluded.
 ffi.C.ml_close(ffi.C.curbuf,true)
 vim.api.nvim_buf_set_name(buffer,copy)
 ffi.C.ml_recover(true)
 local got=vim.api.nvim_buf_get_lines(buffer,0,-1,true)
 assert(vim.deep_equal(got,expected),'recovered text '..count)
 records[#records+1]={count=count,found=tonumber(found),lines=got,encoding=vim.bo.fileencoding,format=vim.bo.fileformat}
 ffi.C.ml_close(ffi.C.curbuf,true);vim.api.nvim_buf_delete(buffer,{force=true})
end
ffi.C.msg_silent=ffi.C.msg_silent-1
io.write(vim.json.encode(records))
