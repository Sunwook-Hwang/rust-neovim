-- Direct production mark-tree functions on independent Native-compatible trees.
local ffi=require('ffi')
ffi.cdef[[
typedef struct {int32_t row,col;} MTPos;
typedef struct {uint16_t flags,priority;int hl_id;uint32_t conceal_char;} InlineHL;
typedef union {InlineHL hl;uint64_t words[2];} DecorData;
typedef struct {MTPos pos;uint32_t ns,id;uint16_t flags;DecorData decor;} MTKey;
typedef struct {MTKey start;MTPos end_pos;bool end_right_gravity;} MTPair;
typedef struct MTNode MTNode;
typedef struct {uint32_t buckets,size,occupied,upper,keys,capacity;uint32_t *hash;} MapHash;
typedef struct {MapHash hash;uint8_t *keys;} Set;
typedef struct {Set set;uint8_t *values;} Map;
typedef struct {MTNode *root;uint32_t meta_root[5];size_t n_keys,n_nodes;Map index;} MarkTree;
typedef struct {int oldcol,i;} Step;
typedef struct {MTPos pos;int lvl;MTNode *x;int i;Step s[20];size_t intersect_idx;MTPos intersect_pos,intersect_pos_x;} MarkTreeIter;
typedef struct {char *data;size_t size;} TreeString;
void marktree_put_test(MarkTree *,uint32_t,uint32_t,int,int,bool,int,int,bool,bool);
void marktree_clear(MarkTree *);MTKey marktree_lookup_ns(MarkTree *,uint32_t,uint32_t,bool,MarkTreeIter *);
bool marktree_itr_first(MarkTree *,MarkTreeIter *);int marktree_itr_last(MarkTree *,MarkTreeIter *);
bool marktree_itr_next(MarkTree *,MarkTreeIter *);bool marktree_itr_prev(MarkTree *,MarkTreeIter *);MTKey marktree_itr_current(MarkTreeIter *);
bool marktree_itr_get(MarkTree *,int32_t,int,MarkTreeIter *);
bool marktree_itr_get_filter(MarkTree *,int32_t,int,int,int,const uint32_t *,MarkTreeIter *);
bool marktree_itr_next_filter(MarkTree *,MarkTreeIter *,int,int,const uint32_t *);
bool marktree_itr_get_overlap(MarkTree *,int,int,MarkTreeIter *);bool marktree_itr_step_overlap(MarkTree *,MarkTreeIter *,MTPair *);
bool marktree_splice(MarkTree *,int32_t,int,int,int,int,int);
void marktree_move_region(MarkTree *,int,int,int,int,int,int);void marktree_move(MarkTree *,MarkTreeIter *,int,int);
uint64_t marktree_del_itr(MarkTree *,MarkTreeIter *,bool);bool marktree_check_intersections(MarkTree *);
TreeString mt_inspect(MarkTree *,bool,bool);void free(void *);
]]
local records={}
local function key(k)return{k.pos.row,k.pos.col,tonumber(k.ns),tonumber(k.id),tonumber(k.flags)}end
local function inspect(tree,keys,dot)local s=ffi.C.mt_inspect(tree,keys,dot);local text=s.data==nil and ''or ffi.string(s.data,s.size);ffi.C.free(s.data);return text end
local function scan(tree,back)
 local it=ffi.new('MarkTreeIter[1]');local ok=back and ffi.C.marktree_itr_last(tree,it)~=0 or not back and ffi.C.marktree_itr_first(tree,it);local output={}
 while ok do output[#output+1]=key(ffi.C.marktree_itr_current(it));assert(#output<5000);ok=back and ffi.C.marktree_itr_prev(tree,it)or not back and ffi.C.marktree_itr_next(tree,it)end
 return output
end
local function snapshot(tree,label)
 local meta={};for i=0,4 do meta[#meta+1]=tonumber(tree[0].meta_root[i])end
 records[#records+1]={label,tonumber(tree[0].n_keys),tonumber(tree[0].n_nodes),meta,scan(tree,false),scan(tree,true),inspect(tree,true,false)}
end
local seed=271828
local function random(n)seed=(seed*48271)%2147483647;return seed%n end
for _,count in ipairs({0,1,18,19,20,64,420})do
 local tree=ffi.new('MarkTree[1]');local it=ffi.new('MarkTreeIter[1]');local pair=ffi.new('MTPair[1]')
 for id=1,count do
  local row=random(20);local col=random(40);local paired=id%3~=0
  ffi.C.marktree_put_test(tree,id%4,id,row,col,id%2==0,paired and row+random(8)or -1,paired and col+random(12)or -1,id%5==0,id%2~=0)
 end
 snapshot(tree,'insert:'..count);records[#records+1]={'dot',count,inspect(tree,false,true)}
 for query=1,12 do
  local row=random(30);local col=random(40);local ok=ffi.C.marktree_itr_get(tree,row,col,it);records[#records+1]={'get',count,row,col,ok,ok and key(ffi.C.marktree_itr_current(it))or {}}
  local filter=ffi.new('uint32_t[5]');filter[0]=0xffffffff;local filtered={};ok=ffi.C.marktree_itr_get_filter(tree,row,col,100,100,filter,it)
  while ok do filtered[#filtered+1]=key(ffi.C.marktree_itr_current(it));assert(#filtered<5000);ok=ffi.C.marktree_itr_next_filter(tree,it,100,100,filter)end
  records[#records+1]={'filter',count,row,col,filtered}
  local overlap={};ok=ffi.C.marktree_itr_get_overlap(tree,row,col,it)
  if ok then while ffi.C.marktree_itr_step_overlap(tree,it,pair)do overlap[#overlap+1]={key(pair[0].start),pair[0].end_pos.row,pair[0].end_pos.col,pair[0].end_right_gravity};assert(#overlap<5000)end end
  records[#records+1]={'overlap',count,row,col,overlap}
 end
 for i=1,8 do local row=random(20);local col=random(20);local oldrow=i%3;local oldcol=random(8);local newrow=i%2;local newcol=random(10);local changed=ffi.C.marktree_splice(tree,row,col,oldrow,oldcol,newrow,newcol);records[#records+1]={'splice',count,i,changed};snapshot(tree,'splice:'..count..':'..i)end
 if count>0 then
  for id=1,math.min(count,32)do local k=ffi.C.marktree_lookup_ns(tree,id%4,id,false,it);if k.pos.row>=0 then ffi.C.marktree_move(tree,it,random(25),random(50))end end
  snapshot(tree,'moved:'..count)
  ffi.C.marktree_move_region(tree,2,0,5,12,30,3);snapshot(tree,'region:'..count)
  while ffi.C.marktree_itr_first(tree,it)do local other=ffi.C.marktree_del_itr(tree,it,false);records[#records+1]={'delete',count,tonumber(other)}end
  snapshot(tree,'empty:'..count)
 end
 ffi.C.marktree_clear(tree);records[#records+1]={'cleared',count,tonumber(tree[0].n_nodes),tonumber(tree[0].n_keys)}
end
io.write(vim.json.encode(records),'\n')
