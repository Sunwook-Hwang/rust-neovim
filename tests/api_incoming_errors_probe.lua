local ffi=require('ffi')
ffi.cdef[[typedef struct {int type;char *msg;} IncomingError;void reovim_incoming_error_snapshot(int,int,const char*,size_t,IncomingError*);void reovim_incoming_error_release(IncomingError*);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));local rows={}
for which=0,20 do
 for variant=0,10 do
  for _,case in ipairs({{'',0},{'한🙂',1},{'a%sb',4},{'a\000b',4},{'precision',2147483648},{string.rep('x',1024*1024+17),1024*1024+17}})do
   local err=ffi.new('IncomingError[1]');lib.reovim_incoming_error_snapshot(which,variant,case[1],case[2],err)
   assert(err[0].type~=-1 and err[0].msg~=nil)
   local text=ffi.string(err[0].msg);assert(#text<=1024*1024-1)
   rows[#rows+1]={which,variant,case[2],err[0].type,#text,vim.fn.sha256(text)}
   lib.reovim_incoming_error_release(err);assert(err[0].type==-1 and err[0].msg==nil)
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close()
