-- Direct undo production-symbol comparisons. API operations prepare/read fixtures only.
local ffi=require('ffi')
ffi.cdef[[
extern void *curbuf;extern int msg_silent;
void u_clearallandblockfree(void*);int u_save(int,int);int u_inssub(int);int u_savedel(int,int);
void u_sync(bool);void u_undo(int);void u_redo(int);bool u_undo_and_forget(int,bool);
void undo_time(int,bool,bool,bool);void u_update_save_nr(void*);
int ml_replace(int,char*,bool);int ml_append_flags(int,char*,int,int);int ml_delete(int);
void changed_bytes(int,int);void changed_lines(void*,int,int,int,int,bool);
void extmark_splice_cols(void*,int,int,int,int,int);
]]
ffi.C.msg_silent=ffi.C.msg_silent+1
local records={}
local function read() return vim.api.nvim_buf_get_lines(0,0,-1,true) end
local function same(lines)
 local got=read();assert(#got==#lines,'line count mismatch')
 for i,s in ipairs(lines) do assert(got[i]==s,'line '..i..' '..got[i]..' / '..s) end
 records[#records+1]={lines=got,cursor=vim.api.nvim_win_get_cursor(0)}
end
local function replace(line,s)
 assert(ffi.C.u_save(line-1,line+1)==1)
 local old=#vim.api.nvim_buf_get_lines(0,line-1,line,true)[1]
 assert(ffi.C.ml_replace(line,ffi.cast('char*',s),true)==1)
 ffi.C.extmark_splice_cols(ffi.C.curbuf,line-1,0,old,#s,1)
 ffi.C.changed_bytes(line,0);ffi.C.u_sync(true)
end
for _,count in ipairs({1,3,31,257}) do
 local initial={};for i=1,count do initial[i]='line '..i..' 한글🙂' end
 vim.api.nvim_buf_set_lines(0,0,-1,true,initial)
 ffi.C.u_clearallandblockfree(ffi.C.curbuf)
 vim.bo.undolevels=1000;vim.bo.modified=false
 local base=vim.fn.undotree().seq_last
 local ns=vim.api.nvim_create_namespace('storage-undo-'..count)
 local mark=vim.api.nvim_buf_set_extmark(0,ns,0,0,{right_gravity=true})
 replace(1,'first replacement🙂')
 local replaced=vim.deepcopy(initial);replaced[1]='first replacement🙂';same(replaced)
 assert(ffi.C.u_inssub(count+1)==1);assert(ffi.C.ml_append_flags(count,ffi.cast('char*','tail insert'),0,0)==1)
 ffi.C.changed_lines(ffi.C.curbuf,count+1,0,count+1,1,true);ffi.C.u_sync(true)
 local inserted=vim.deepcopy(replaced);inserted[#inserted+1]='tail insert';same(inserted)
 assert(ffi.C.u_savedel(1,1)==1);assert(ffi.C.ml_delete(1)==1)
 ffi.C.changed_lines(ffi.C.curbuf,1,0,2,-1,true);ffi.C.u_sync(true)
 local deleted=vim.deepcopy(inserted);table.remove(deleted,1);same(deleted)
 for _,want in ipairs({inserted,replaced,initial}) do ffi.C.u_undo(1);same(want) end
 for _,want in ipairs({replaced,inserted,deleted}) do ffi.C.u_redo(1);same(want) end
 ffi.C.u_undo(1);same(inserted)
 replace(1,'alternative branch');local branch=vim.deepcopy(inserted);branch[1]='alternative branch';same(branch)
 ffi.C.undo_time(base+2,false,false,true);same(inserted)
 ffi.C.undo_time(base+3,false,false,true);same(deleted)
 ffi.C.undo_time(base+4,false,false,true);same(branch)
 ffi.C.u_update_save_nr(ffi.C.curbuf)
 replace(1,'after save');local after=vim.deepcopy(branch);after[1]='after save';same(after)
 ffi.C.undo_time(-1,false,true,false);same(branch)
 ffi.C.undo_time(1,false,true,false);same(after)
 assert(ffi.C.u_undo_and_forget(1,true));same(branch)
 records[#records+1]={extmark=vim.api.nvim_buf_get_extmark_by_id(0,ns,mark,{}),tree=vim.fn.undotree()}
end
-- Save an empty buffer and replace its sole line, exercising the dummy line path.
vim.api.nvim_buf_set_lines(0,0,-1,true,{''});ffi.C.u_clearallandblockfree(ffi.C.curbuf)
replace(1,'from empty');same({'from empty'});ffi.C.u_undo(1);same({''});ffi.C.u_redo(1);same({'from empty'})
ffi.C.msg_silent=ffi.C.msg_silent-1
-- Timestamp/walk numbering is not a behavioral output; omit wall-clock timestamps.
local function scrub(tree)
 tree.time_cur=nil
 local function entries(list)
  for _,entry in ipairs(list or {}) do entry.time=nil;if entry.alt then entries(entry.alt) end end
 end
 entries(tree.entries)
end
for _,record in ipairs(records) do if record.tree then scrub(record.tree) end end
io.write(vim.json.encode({cases=#records,records=records})..'\n')
