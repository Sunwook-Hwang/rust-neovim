-- Times only the production persistent-undo read controller and its file/allocation services.
local ffi=require('ffi')
ffi.cdef[[
extern void *curbuf;extern int msg_silent;
void u_clearallandblockfree(void*);int u_save(int,int);void u_sync(bool);int ml_replace(int,char*,bool);void changed_bytes(int,int);
void u_compute_hash(void*,uint8_t*);void u_write_undo(const char*,bool,void*,uint8_t*);void u_read_undo(char*,uint8_t*,const char*);
]]
ffi.C.msg_silent=ffi.C.msg_silent+1;vim.bo.undolevels=10000
local prepare=os.getenv('STORAGE_BENCH_PREPARE')=='1';local directory=assert(os.getenv('STORAGE_PROBE_DIR'));local rows={}
for _,n in ipairs({3,31,32,128,512,2048}) do
 local filename=directory..'/undo-'..n
 vim.api.nvim_buf_set_lines(0,0,-1,true,{'initial','tail'});ffi.C.u_clearallandblockfree(ffi.C.curbuf)
 if prepare then
  for i=1,n do
   assert(ffi.C.u_save(0,2)==1);assert(ffi.C.ml_replace(1,ffi.cast('char*','change '..i),true)==1)
   ffi.C.changed_bytes(1,0);ffi.C.u_sync(true)
  end
 else
  assert(ffi.C.ml_replace(1,ffi.cast('char*','change '..n),true)==1)
 end
 local hash=ffi.new('uint8_t[32]');ffi.C.u_compute_hash(ffi.C.curbuf,hash)
 if prepare then ffi.C.u_write_undo(filename,true,ffi.C.curbuf,hash)
 else
  local path=ffi.cast('char*',filename)
  for _=1,2 do ffi.C.u_read_undo(path,hash,nil) end
  local count=20;local start=vim.uv.hrtime()
  for _=1,count do ffi.C.u_read_undo(path,hash,nil) end
  local elapsed=vim.uv.hrtime()-start
  local tree=vim.fn.undotree();assert(#tree.entries==n and tree.seq_cur>=n)
  rows[#rows+1]={headers=n,ns=elapsed/count,sequence=tree.seq_cur}
 end
end
ffi.C.msg_silent=ffi.C.msg_silent-1
io.write(vim.json.encode(rows))
