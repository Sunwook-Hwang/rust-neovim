-- Production function contracts. API calls only prepare/read fixtures; no UI workload.
local ffi=require('ffi')
ffi.cdef[[
extern void *curbuf;extern int State,msg_silent,emsg_silent,orig_line_count,vr_lines_changed,end_comment_pending,ai_col;
extern bool did_ai,did_si,can_si,can_si_back;
bool open_line(int,int,int,bool*);void replace_flush(void);int u_save(int,int);void u_sync(bool);
void u_clearallandblockfree(void*);int ml_replace(int,char*,bool);void changed_bytes(int,int);
void u_compute_hash(void*,uint8_t*);void u_write_undo(const char*,bool,void*,uint8_t*);
void u_read_undo(char*,uint8_t*,const char*);void u_undo(int);void u_redo(int);
int resolve_symlink(const char*,char*);int recover_names(char*,bool,void*,int,char**);
]]
local records={open={},undo={},corrupt={},width={}}
local function read_bytes()
 local result={}
 for _,line in ipairs(vim.api.nvim_buf_get_lines(0,0,-1,true)) do result[#result+1]=(line:gsub('.',function(c)return string.format('%02x',c:byte())end)) end
 return result
end
local oldstate=ffi.C.State
ffi.C.msg_silent=ffi.C.msg_silent+1
local comments={'s1:/*,mb:*,ex:*/','b:#','s1:/**,mb:*,ex:*/','s1:🙂,mr:漢,e:尾','s1:/*,ml:*,e:*/','f:NOTE'}
local texts={'alpha beta','  alpha  beta','\tif (x) {','/* comment','  * body',' */',' # note','🙂 words','NOTE text',''}
for _,com in ipairs(comments) do
 for _,text in ipairs(texts) do
  for _,dir in ipairs({1,-1}) do
   for _,state in ipairs({1,16,272,784}) do
    -- Insert splitting is defined only for the forward direction.
    if dir==1 or state==1 then
     for _,flags in ipairs({0,3,10,18,66}) do
      vim.api.nvim_buf_set_lines(0,0,-1,true,{'prior',text,'tail'})
      ffi.C.u_clearallandblockfree(ffi.C.curbuf);vim.bo.undolevels=1000
      vim.bo.autoindent=true;vim.bo.smartindent=false;vim.bo.cindent=false;vim.bo.indentexpr='';vim.bo.lisp=false
      vim.bo.comments=com;vim.bo.copyindent=false;vim.bo.expandtab=true;vim.bo.shiftwidth=4;vim.bo.tabstop=8
      vim.api.nvim_win_set_cursor(0,{2,math.min(2,#text)})
      ffi.C.State=state;ffi.C.orig_line_count=3;ffi.C.vr_lines_changed=0
      ffi.C.did_ai=false;ffi.C.did_si=false;ffi.C.can_si=false;ffi.C.can_si_back=false
      assert(ffi.C.u_save(1,4)==1)
      local did=ffi.new('bool[1]')
      assert(ffi.C.open_line(dir,flags,6,did))
      records.open[#records.open+1]={lines=read_bytes(),cursor=vim.api.nvim_win_get_cursor(0),comment=did[0],ending=tonumber(ffi.C.end_comment_pending),ai=tonumber(ffi.C.ai_col),did_ai=ffi.C.did_ai,did_si=ffi.C.did_si}
      ffi.C.State=oldstate
     end
    end
   end
  end
 end
end
-- Indent/copyindent, syntax/comment and lisp controllers.
for _,mode in ipairs({'smart','cin','lisp','copy'}) do
 for _,text in ipairs({'if (x) {','\t  body','  /* start','(defun a ()',' #define X 1'}) do
  vim.api.nvim_buf_set_lines(0,0,-1,true,{'prior',text,'tail'})
  ffi.C.u_clearallandblockfree(ffi.C.curbuf);vim.bo.comments='s1:/*,mb:*,ex:*/'
  vim.bo.smartindent=mode=='smart';vim.bo.cindent=mode=='cin';vim.bo.lisp=mode=='lisp';vim.bo.copyindent=mode=='copy';vim.bo.autoindent=true
  vim.api.nvim_win_set_cursor(0,{2,0});ffi.C.did_ai=false;ffi.C.State=1
  assert(ffi.C.u_save(1,4)==1);assert(ffi.C.open_line(1,3,0,nil))
  records.open[#records.open+1]={lines=read_bytes(),cursor=vim.api.nvim_win_get_cursor(0),ai=tonumber(ffi.C.ai_col)}
 end
end
ffi.C.State=oldstate;vim.bo.smartindent=false;vim.bo.cindent=false;vim.bo.lisp=false;vim.bo.copyindent=false
for _,leader in ipairs({'A\t/*','AB\t/*','A'..string.char(1)..'/*'}) do
 for _,replacement in ipairs({'***','****','*****'}) do
  vim.api.nvim_buf_set_lines(0,0,-1,true,{'prior',leader..' body','tail'})
  ffi.C.u_clearallandblockfree(ffi.C.curbuf);vim.bo.comments='s1:'..leader..',mr:'..replacement..',e:*/'
  vim.bo.autoindent=true;vim.api.nvim_win_set_cursor(0,{2,0});ffi.C.did_ai=false;ffi.C.State=1
  assert(ffi.C.u_save(1,4)==1);assert(ffi.C.open_line(1,2,0,nil))
  records.width[#records.width+1]={lines=read_bytes(),cursor=vim.api.nvim_win_get_cursor(0)}
 end
end

local dir=assert(os.getenv('STORAGE_PROBE_DIR'))
local filename=dir..'/undo'
for _,count in ipairs({1,3,31,32,65,257}) do
 vim.api.nvim_buf_set_lines(0,0,-1,true,{'initial🙂','tail'})
 ffi.C.u_clearallandblockfree(ffi.C.curbuf);vim.bo.undolevels=10000
 for i=1,count do
  assert(ffi.C.u_save(0,2)==1)
  assert(ffi.C.ml_replace(1,ffi.cast('char*','change '..i..' 한글'),true)==1)
  ffi.C.changed_bytes(1,0);ffi.C.u_sync(true)
 end
 local hash=ffi.new('uint8_t[32]');ffi.C.u_compute_hash(ffi.C.curbuf,hash)
 local tree=vim.fn.undotree();local seq=tree.seq_cur
 ffi.C.u_write_undo(filename,true,ffi.C.curbuf,hash)
 local file=assert(io.open(filename,'rb'));local encoded=file:read('*a');file:close()
 if count==65 then
  local function changed_bytes_at(text,pos,bytes)return text:sub(1,pos-1)..bytes..text:sub(pos+#bytes)end
  local marker=string.char(0x5f,0xd0);local first=assert(encoded:find(marker,1,true));local second=assert(encoded:find(marker,first+2,true))
  local broken={
   encoded:sub(1,4),changed_bytes_at(encoded,1,'X'),changed_bytes_at(encoded,10,string.char(0,9)),
   changed_bytes_at(encoded,12,string.char((encoded:byte(12)+1)%256)),
   changed_bytes_at(encoded,44,string.char(0,0,0,99)),
   changed_bytes_at(encoded,first+18,string.char(0,0,0,0)),
   changed_bytes_at(encoded,second+18,encoded:sub(first+18,first+21)),
   changed_bytes_at(encoded,#encoded-1,string.char(0,0)),
  }
  for index,bytes in ipairs(broken) do
   local path=dir..'/corrupt';local output=assert(io.open(path,'wb'));output:write(bytes);output:close()
   vim.v.errmsg='';ffi.C.emsg_silent=ffi.C.emsg_silent+1
   ffi.C.u_read_undo(ffi.cast('char*',path),hash,nil)
   ffi.C.emsg_silent=ffi.C.emsg_silent-1
   assert(vim.fn.undotree().seq_cur==seq,'corruption changed installed tree')
   records.corrupt[#records.corrupt+1]={case=index,error=vim.v.errmsg:gsub(vim.pesc(dir),'DIR'),sequence=seq}
  end
 end
 ffi.C.u_clearallandblockfree(ffi.C.curbuf)
 ffi.C.u_read_undo(ffi.cast('char*',filename),hash,nil)
 local loaded=vim.fn.undotree();assert(loaded.seq_cur==seq and #loaded.entries==#tree.entries)
 ffi.C.u_undo(1);local previous=vim.api.nvim_buf_get_lines(0,0,-1,true);ffi.C.u_redo(1)
 records.undo[#records.undo+1]={count=count,digest=vim.fn.sha256(ffi.string(hash,32)),sequence=loaded.seq_cur,headers=#loaded.entries,previous=previous,current=vim.api.nvim_buf_get_lines(0,0,-1,true)}
end
ffi.C.msg_silent=ffi.C.msg_silent-1
io.write(vim.json.encode(records))
