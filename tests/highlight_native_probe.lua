-- Direct production highlight functions; API calls only establish groups/providers.
local ffi=require('ffi')
ffi.cdef[[
typedef struct Object Object;typedef struct Pair Pair;
typedef struct{char *data;size_t size;}String;
typedef struct{size_t size,capacity;Object *items;}Array;
typedef struct{size_t size,capacity;Pair *items;}Dict;
typedef union{bool boolean;int64_t integer;double floating;String string;Array array;Dict dict;int lua_ref;}Data;
struct Object{int type;Data data;};struct Pair{String key;Object value;};
typedef struct{int type;char *msg;}Error;
typedef struct{char *block;size_t position,size;}Arena;
typedef struct{int32_t rgb_ae_attr,cterm_ae_attr,rgb_fg_color,rgb_bg_color,rgb_sp_color;int16_t cterm_fg_color,cterm_bg_color;int32_t hl_blend,url;}HlAttrs;
typedef struct{uint64_t present;
bool altfont;
bool blink;
bool bold;
bool conceal;
bool dim;
bool italic;
bool nocombine;
bool overline;
bool reverse;
bool standout;
bool strikethrough;
bool undercurl;
bool underdashed;
bool underdotted;
bool underdouble;
bool underline;
bool default;
Dict cterm;
Object foreground;
Object fg;
Object background;
Object bg;
Object ctermfg;
Object ctermbg;
Object special;
Object sp;
int64_t link;
int64_t link_global;
bool fallback;
int64_t blend;
bool fg_indexed;
bool bg_indexed;
bool force;
bool update;
String url;}KeyHighlight;
HlAttrs dict2hlattrs(KeyHighlight *,bool,int *,HlAttrs *,Error *);
void hlattrs2dict(Dict *,Dict *,HlAttrs,bool,bool);
Dict hl_get_attr_by_id(int64_t,bool,Arena *,Error *);
Array hl_inspect(int,Arena *);
HlAttrs syn_attr2entry(int);int hl_get_syn_attr(int,int,HlAttrs);int hl_get_term_attr(HlAttrs *);
int hl_combine_attr(int,int);int hl_blend_attrs(int,int,bool *);int hl_apply_winblend(int,int);
int hl_get_underline(void);int hl_add_url(int,const char *);const char *hl_get_url(uint32_t);
void *arena_finish(Arena *);void arena_mem_free(void *);void api_clear_error(Error *);
int syn_name2id(const char *);int syn_name2attr(const char *);int syn_id2attr(int);char *syn_id2name(int);
int syn_get_final_id(int);bool highlight_exists(const char *);int highlight_num_groups(void);
char *highlight_group_name(int);int highlight_link_id(int);
int ns_get_hl(int *,int,bool,bool);bool hl_check_ns(void);bool win_check_ns_hl(void *);
bool hl_ns_get_attrs(int,int,bool *,HlAttrs *);void update_ns_hl(int);void update_window_hl(void *,bool);
int win_bg_attr(void *);void hl_invalidate_blends(void);bool highlight_use_hlstate(void);void clear_hl_tables(bool);
extern void *curwin;extern int ns_hl_fast,ns_hl_win,ns_hl_global,ns_hl_active;
]]
local masks={bg=2,fg=4,sp=8,dim=16,url=32,bold=64,link=128,blend=256,force=512,blink=1024,cterm=2048,italic=4096,update=8192,reverse=16384,default=32768,altfont=65536,conceal=131072,special=262144,ctermfg=524288,ctermbg=1048576,fallback=2097152,overline=4194304,standout=8388608,nocombine=16777216,undercurl=33554432,underline=67108864,background=134217728,bg_indexed=268435456,foreground=536870912,fg_indexed=1073741824,link_global=2147483648,underdashed=4294967296,underdotted=8589934592,underdouble=17179869184,strikethrough=34359738368}
local records={}
local function attrs(a)return {a.rgb_ae_attr,a.cterm_ae_attr,a.rgb_fg_color,a.rgb_bg_color,a.rgb_sp_color,a.cterm_fg_color,a.cterm_bg_color,a.hl_blend,a.url}end
local function object(o)
 if o.type==0 then return {'nil'} elseif o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer)
 elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size)
 elseif o.type==5 then local t={};for i=0,tonumber(o.data.array.size)-1 do t[#t+1]=object(o.data.array.items[i])end;return t
 elseif o.type==6 then local t={};for i=0,tonumber(o.data.dict.size)-1 do local p=o.data.dict.items[i];t[#t+1]={ffi.string(p.key.data,p.key.size),object(p.value)}end;return t end
 error('unexpected object '..o.type)
end
local function dict(d)local o=ffi.new('Object');o.type=6;o.data.dict=d;return object(o)end
local function array(d)local o=ffi.new('Object');o.type=5;o.data.array=d;return object(o)end
local function err(e)return {e[0].type,e[0].msg~=nil and ffi.string(e[0].msg)or ''}end
local function inspect(id)
 local arena=ffi.new('Arena[1]');local e=ffi.new('Error[1]',{{type=-1}})
 records[#records+1]={'inspect',id,array(ffi.C.hl_inspect(id,arena)),dict(ffi.C.hl_get_attr_by_id(id,true,arena,e)),err(e)}
 ffi.C.api_clear_error(e);ffi.C.arena_mem_free(ffi.C.arena_finish(arena))
end
local function empty()return ffi.new('HlAttrs',{rgb_fg_color=-1,rgb_bg_color=-1,rgb_sp_color=-1,hl_blend=-1,url=-1})end
for _,rgb in ipairs({false,true})do
 for index=0,65 do
  local d=ffi.new('KeyHighlight[1]');local base=ffi.new('HlAttrs[1]',{empty()});local link=ffi.new('int[1]',{-1});local e=ffi.new('Error[1]',{{type=-1}})
  local flags={'reverse','bold','italic','underline','undercurl','underdouble','underdotted','underdashed','standout','strikethrough','altfont','dim','blink','conceal','overline','fg_indexed','bg_indexed','nocombine','default'}
  for i,n in ipairs(flags)do if (index+i)%3==0 then d[0].present=d[0].present+masks[n];d[0][n]=index%2==0 end end
  if index%2==1 then base[0].rgb_ae_attr=65535;base[0].cterm_ae_attr=127;base[0].rgb_fg_color=123;base[0].hl_blend=17 end
  for i,n in ipairs({'fg','foreground','bg','background','sp','special','ctermfg','ctermbg'})do
   if (index+i)%4==0 then d[0].present=d[0].present+masks[n];local o=d[0][n]
    if index%5==0 then o.type=1;o.data.boolean=true
    elseif index%5==1 then o.type=4;o.data.string.data=ffi.cast('char *','NONE');o.data.string.size=4
    elseif index%5==2 then o.type=4;o.data.string.data=ffi.cast('char *','red');o.data.string.size=3
    else o.type=2;o.data.integer=index*257-1 end
   end
  end
  if index%3==0 then d[0].present=d[0].present+masks.blend;d[0].blend=index%2==0 and 101 or index end
  if index%7==0 then d[0].present=d[0].present+masks.link;d[0].link=11 end
  local term_pairs=ffi.new('Pair[2]')
  if index%6==0 then
   d[0].present=d[0].present+masks.cterm
   for i,n in ipairs({'bold','undercurl'})do term_pairs[i-1].key.data=ffi.cast('char *',n);term_pairs[i-1].key.size=#n;term_pairs[i-1].value.type=1;term_pairs[i-1].value.data.boolean=index%4==0 end
   d[0].cterm.size=2;d[0].cterm.capacity=2;d[0].cterm.items=term_pairs
  end
  if index%11==0 then d[0].present=d[0].present+masks.link_global;d[0].link_global=22 end
  local a=ffi.C.dict2hlattrs(d,rgb,index%4==0 and nil or link,index%2==0 and nil or base,e)
  records[#records+1]={'convert',rgb,index,attrs(a),link[0],err(e)};ffi.C.api_clear_error(e)
  for _,short in ipairs({false,true})do
   local pairs=ffi.new('Pair[24]');local other=ffi.new('Pair[24]');local output=ffi.new('Dict[1]',{{capacity=24,items=pairs}});local separate=ffi.new('Dict[1]',{{capacity=24,items=other}})
   ffi.C.hlattrs2dict(output,index%2==0 and nil or separate,a,rgb,short)
   records[#records+1]={'dict',rgb,index,short,dict(output[0]),dict(separate[0])}
  end
 end
end
for _,active in ipairs({false,true})do
 if active then records[#records+1]={'hlstate',ffi.C.highlight_use_hlstate(),ffi.C.highlight_use_hlstate()}end
 local ids={0};for i=1,24 do
  local a=empty();a.rgb_fg_color=i*7919;a.cterm_fg_color=i+1;a.rgb_ae_attr=i%8;a.hl_blend=i%4==0 and i or -1
  local id=ffi.C.hl_get_syn_attr(0,0,a);ids[#ids+1]=id;records[#records+1]={'syntax',active,i,id,attrs(ffi.C.syn_attr2entry(id))}
  local ap=ffi.new('HlAttrs[1]',{a});local term=ffi.C.hl_get_term_attr(ap);inspect(term)
 end
 for i=1,#ids do for j=1,#ids do
  local a,b=ids[i],ids[j];local combined=ffi.C.hl_combine_attr(a,b)
  records[#records+1]={'combine',active,i,j,combined,attrs(ffi.C.syn_attr2entry(combined))}
  if i%4==0 and j%3==0 then for _,through in ipairs({false,true})do local flag=ffi.new('bool[1]',{through});local blend=ffi.C.hl_blend_attrs(a,b,flag);records[#records+1]={'blend',active,i,j,through,flag[0],blend,attrs(ffi.C.syn_attr2entry(blend))};inspect(blend)end end
 end end
 for i=1,3 do local id=ffi.C.hl_add_url(ids[i+1],'https://example.invalid/'..i);local a=ffi.C.syn_attr2entry(id);records[#records+1]={'url',active,i,id,ffi.string(ffi.C.hl_get_url(a.url)),attrs(a)}end
 inspect(-1);inspect(0);inspect(2147483647);records[#records+1]={'underline',active,ffi.C.hl_get_underline()}
end
for i=1,12 do vim.api.nvim_set_hl(0,'Probe'..i,{fg=i*9919,bg=i*23,bold=i%2==0,blend=i%3==0 and 20 or nil})end
vim.api.nvim_set_hl(0,'ProbeLink',{link='Probe2'})
for i=1,14 do local name=i==13 and 'ProbeLink'or i==14 and 'MissingProbe'or 'Probe'..i
 local id=ffi.C.syn_name2id(name);records[#records+1]={'group',name,id,ffi.C.highlight_exists(name),ffi.C.syn_name2attr(name),ffi.string(ffi.C.syn_id2name(id)),ffi.C.syn_get_final_id(id)}
 if id>0 then records[#records+1]={'group-slot',ffi.string(ffi.C.highlight_group_name(id-1)),ffi.C.highlight_link_id(id-1)}end
end
records[#records+1]={'groups-count',ffi.C.highlight_num_groups()}
local ns=vim.api.nvim_create_namespace('highlight-contract')
for i=1,12 do vim.api.nvim_set_hl(ns,'Probe'..i,{fg=i*91,default=i%2==0})end
vim.api.nvim_set_hl(ns,'ProbeLink',{link='Probe3'})
for i=1,13 do local id=ffi.C.syn_name2id(i==13 and 'ProbeLink'or 'Probe'..i)
 for _,link in ipairs({false,true})do for _,nodefault in ipairs({false,true})do local n=ffi.new('int[1]',{ns});local result=ffi.C.ns_get_hl(n,id,link,nodefault);records[#records+1]={'namespace',i,link,nodefault,n[0],result};local opt=ffi.new('bool[1]',{nodefault});local a=ffi.new('HlAttrs[1]',{empty()});local ok=ffi.C.hl_ns_get_attrs(ns,id,opt,a);records[#records+1]={'ns-attrs',i,nodefault,ok,opt[0],attrs(a[0])}end end
end
ffi.C.update_ns_hl(ns)
for _,n in ipairs({0,ns})do ffi.C.ns_hl_global=n;records[#records+1]={'check-ns',n,ffi.C.hl_check_ns(),ffi.C.hl_check_ns(),ffi.C.ns_hl_active};ffi.C.update_window_hl(ffi.C.curwin,true);records[#records+1]={'window',n,ffi.C.win_bg_attr(ffi.C.curwin),ffi.C.win_check_ns_hl(ffi.C.curwin)}end
local callback_calls={}
for mode=1,4 do
 local callback_ns=vim.api.nvim_create_namespace('highlight-definition-'..mode)
 vim.api.nvim_set_decoration_provider(callback_ns,{_on_hl_def=function(n,name,link)
  callback_calls[#callback_calls+1]={mode,n,name,link}
  if mode==1 then return {fg=12345,bold=true,fallback=false}
  elseif mode==2 then return {link='Probe2',fallback=true}
  elseif mode==3 then return {bg=54321,fallback=true,default=true}
  else return {blend=101,fg=1}end
 end})
 local id=ffi.C.syn_name2id('Probe1')
 for repetition=1,3 do for _,link in ipairs({false,true})do
  local n=ffi.new('int[1]',{callback_ns});local result=ffi.C.ns_get_hl(n,id,link,false)
  records[#records+1]={'definition',mode,repetition,link,n[0],result,attrs(ffi.C.syn_attr2entry(result))}
 end end
end
records[#records+1]={'definition-calls',callback_calls}
ffi.C.hl_invalidate_blends();records[#records+1]={'invalidated',ffi.C.win_bg_attr(ffi.C.curwin)}
ffi.C.clear_hl_tables(true);records[#records+1]={'cleared',attrs(ffi.C.syn_attr2entry(0)),ffi.C.hl_get_underline()}
io.write(vim.json.encode(records))
