-- Direct extmark controllers; APIs only materialize initial buffer text.
local ffi=require('ffi')
local f=assert(io.open('tests/marktree_native_probe.lua'));local source=f:read('*a');f:close()
assert(loadstring(source:sub(1,assert(source:find('local records=',1,true))-1)))()
ffi.cdef[[
extern void *curbuf;
typedef union {InlineHL hl;uint64_t words[2];} InlineData;
typedef struct {bool ext;InlineData data;} InlineDecor;
typedef struct {size_t size,capacity;MTPair *items;} PairVec;
typedef struct {int start_row,start_col,old_row,old_col,new_row,new_col;ptrdiff_t start_byte,old_byte,new_byte;} ExtSplice;
typedef struct {int start_row,start_col,extent_row,extent_col,new_row,new_col;ptrdiff_t start_byte,extent_byte,new_byte;} ExtMove;
typedef struct {uint64_t mark;int old_row,old_col;bool invalidated;} SavePos;
typedef struct {int type;union {ExtSplice splice;ExtMove move;SavePos savepos;}data;} UndoObj;
void extmark_set(void *,uint32_t,uint32_t *,int,int,int,int,InlineDecor,uint16_t,bool,bool,bool,bool,void *);
bool extmark_del_id(void *,uint32_t,uint32_t);
bool extmark_clear(void *,uint32_t,int,int,int,int);
PairVec extmark_get(void *,uint32_t,int,int,int,int,int64_t,int,bool);
MTPair extmark_from_id(void *,uint32_t,uint32_t);
void extmark_free_all(void *);
void extmark_splice(void *,int,int,int,int,ptrdiff_t,int,int,ptrdiff_t,int);
void extmark_splice_cols(void *,int,int,int,int,int);
void extmark_splice_impl(void *,int,int,ptrdiff_t,int,int,ptrdiff_t,int,int,ptrdiff_t,int);
void extmark_move_region(void *,int,int,ptrdiff_t,int,int,ptrdiff_t,int,int,ptrdiff_t,int);
void extmark_adjust(void *,int,int,int,int,int);
void extmark_apply_undo(UndoObj,bool);
]]
local records={}
local function pair(p)
 local k=p.start
 return {k.pos.row,k.pos.col,tonumber(k.ns),tonumber(k.id),tonumber(k.flags),
   p.end_pos.row,p.end_pos.col,p.end_right_gravity}
end
local function snapshot(b,label)
 local output={}
 for _,overlap in ipairs({false,true})do
  for _,ns in ipairs({1,2,4294967295})do
   for _,filter in ipairs({1,32,2})do
    local v=ffi.C.extmark_get(b,ns,0,0,2000,2000,100000,filter,overlap)
    local rows={};for i=0,tonumber(v.size)-1 do rows[#rows+1]=pair(v.items[i])end
    records[#records+1]={label,overlap,ns,filter,rows};ffi.C.free(v.items)
   end
  end
 end
 for ns=1,2 do for id=1,20 do output[#output+1]=pair(ffi.C.extmark_from_id(b,ns,id))end end
 records[#records+1]={label,'ids',output}
end
local lines={};for i=1,300 do lines[i]=string.rep('abcdef',20)end
vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
local b=ffi.C.curbuf
for _,count in ipairs({0,1,19,20,64,420})do
 ffi.C.extmark_free_all(b)
 local decor=ffi.new('InlineDecor');local id=ffi.new('uint32_t[1]')
 for i=1,count do
  id[0]=i
  ffi.C.extmark_set(b,i%2+1,id,i%80,i%19,i%3==0 and -1 or i%80+5,
   i%23,decor,i%4==0 and 256 or 0,i%2==0,i%3==0,i%7==0,i%5==0,nil)
 end
 snapshot(b,'created:'..count)
 for i=1,math.min(count,20)do
  id[0]=i;ffi.C.extmark_set(b,i%2+1,id,i%80,i%19,-1,0,decor,0,true,false,false,false,nil)
 end
 snapshot(b,'revised:'..count)
 id[0]=0;ffi.C.extmark_set(b,1,id,2,3,4,8,decor,256,false,true,false,true,nil)
 records[#records+1]={'auto-id',count,tonumber(id[0])}
 for i=1,4 do
  ffi.C.extmark_splice_impl(b,i,2,i*121+2,2,3,245,1,5,126,i%2==0 and 1 or 2)
  ffi.C.extmark_splice_cols(b,i,2,0,3,1)
  ffi.C.extmark_splice_cols(b,i,3,0,2,1)
  ffi.C.extmark_splice_cols(b,i,3,2,0,1)
 end
 snapshot(b,'spliced:'..count)
 ffi.C.extmark_move_region(b,1,0,121,5,4,609,100,2,12102,1)
 snapshot(b,'moved:'..count)
 local u=ffi.new('UndoObj');u.type=1;u.data.move.start_row=1;u.data.move.start_col=0
 u.data.move.extent_row=5;u.data.move.extent_col=4;u.data.move.extent_byte=609
 u.data.move.new_row=100;u.data.move.new_col=2;u.data.move.new_byte=12102;u.data.move.start_byte=121
 ffi.C.extmark_apply_undo(u,true);snapshot(b,'undo-move:'..count)
 ffi.C.extmark_apply_undo(u,false);snapshot(b,'redo-move:'..count)
 u=ffi.new('UndoObj');u.type=0;u.data.splice.start_row=10;u.data.splice.old_col=2;u.data.splice.old_byte=2;u.data.splice.new_col=4;u.data.splice.new_byte=4
 ffi.C.extmark_apply_undo(u,false);ffi.C.extmark_apply_undo(u,true)
 ffi.C.extmark_adjust(b,5,2147483647,2,0,2)
 ffi.C.extmark_adjust(b,5,6,2147483647,-2,2)
 snapshot(b,'adjusted:'..count)
 records[#records+1]={'delete',count,ffi.C.extmark_del_id(b,1,2),ffi.C.extmark_del_id(b,2,9999)}
 records[#records+1]={'clear-range',count,ffi.C.extmark_clear(b,2,3,0,40,100)}
 snapshot(b,'cleared-range:'..count)
 records[#records+1]={'clear-all',count,ffi.C.extmark_clear(b,0,0,0,2000,2000)}
 snapshot(b,'cleared-all:'..count)
end
ffi.C.extmark_free_all(b)
io.write(vim.json.encode(records),'\n')
