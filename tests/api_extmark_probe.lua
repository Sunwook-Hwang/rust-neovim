-- Public extmark API function contracts. No UI attachment, redraw loop or timing.
vim.o.swapfile=false
local api,rows=vim.api,{}
local function record(name,fn) local ok,value=pcall(fn);rows[#rows+1]={name,ok,value} end
local ns=api.nvim_create_namespace('api-extmark-contract')
local other=api.nvim_create_namespace('api-extmark-other')
local function reset() api.nvim_buf_clear_namespace(0,-1,0,-1);api.nvim_buf_set_lines(0,0,-1,true,{'abc','한🙂','', 'last'}) end
reset()
record('namespace stable and anonymous',function()
 local a=api.nvim_create_namespace('api-extmark-contract');local b=api.nvim_create_namespace('');local c=api.nvim_create_namespace('');return {a==ns,b~=c,api.nvim_get_namespaces()}
end)
local options={
 {},{id=31},{id=0},{id=-1},{id=4294967297},{end_row=1,end_col=2},{end_line=1},{end_line=1,end_row=2},{end_row=-1},{end_row=10},{end_row=10,strict=false},{end_col=-1},{end_col=-2},{end_col=2147483648},{end_right_gravity=true},
 {hl_group='Normal'},{hl_group={'Normal','ErrorMsg'}},{hl_group={}},{hl_group={'Normal',true}},{hl_group=true},{hl_eol=true},{priority=0},{priority=65535},{priority=-1},{priority=65536},
 {right_gravity=false},{right_gravity=true,end_row=1,end_col=0,end_right_gravity=true},{undo_restore=false},{invalidate=true,end_row=1,end_col=0},{ui_watched=true},{spell=true},{spell=false},{url='a\000b'},
 {conceal=''},{conceal='a'},{conceal='🙂'},{conceal='é'},{conceal='\t'},{conceal_lines=''},{conceal_lines='x'},{conceal_lines='\000'},
 {sign_text='!'},{sign_text='🙂'},{sign_text='ab'},{sign_text='abcd'},{sign_hl_group='ErrorMsg',number_hl_group='Normal',line_hl_group='Normal',cursorline_hl_group='Normal'},
 {virt_text={{'x'}}},{virt_text={{'한\t',{'Normal','ErrorMsg'}}}},{virt_text={{'empty',{}}}},{virt_text={{'x',true}}},{virt_text={false}},{virt_text={{}}},{virt_text={{'x','Normal','extra'}}},
 {virt_text={{'a\000b'}},virt_text_pos='overlay',virt_text_hide=true,virt_text_repeat_linebreak=true,ui_watched=true},
 {virt_text={{'x'}},virt_text_pos='inline',hl_mode='blend'},
 {virt_text={{'x'}},virt_text_pos='inline',hl_mode='combine'},
 {virt_text_pos='eol'},{virt_text_pos='eol_right_align'},{virt_text_pos='right_align'},{virt_text_pos='overlay'},{virt_text_pos='bad'},{hl_mode='replace'},{hl_mode='combine'},{hl_mode='blend'},{hl_mode='bad'},{virt_text_win_col=9},
 {virt_lines={{{'line','Normal'}},{{'二',{'Normal','ErrorMsg'}}}},virt_lines_above=true,virt_lines_leftcol=true,virt_lines_overflow='scroll'},
 {virt_lines={{{'x'}}},virt_lines_overflow='trunc'}, {virt_lines_overflow='bad'},{virt_lines={false}},{virt_lines={{{'x',true}}}},
 {ephemeral=true},{strict=false},{scoped=true},
}
for oi,opt in ipairs(options) do for _,pos in ipairs({{0,0},{0,-1},{4,0},{5,100},{-1,0},{0,-2}}) do
 reset();record('set '..oi..' '..pos[1]..':'..pos[2],function()
  local ok,result=pcall(api.nvim_buf_set_extmark,0,ns,pos[1],pos[2],vim.deepcopy(opt))
  local all=api.nvim_buf_get_extmarks(0,ns,0,-1,{details=true,hl_name=true})
  return {ok,result,all}
 end)
end end
reset()
for i=0,3 do
 api.nvim_buf_set_extmark(0,ns,i,0,{id=i+1,end_row=i,end_col=i==2 and 0 or 1,hl_group='Normal',right_gravity=i%2==0,undo_restore=i%2==0,invalidate=i%2==1})
 api.nvim_buf_set_extmark(0,other,i,0,{virt_text={{'V','ErrorMsg'}},virt_lines={{{'L'}}}})
end
api.nvim_buf_set_extmark(0,ns,0,1,{sign_text='!',sign_hl_group='ErrorMsg'})
local boundaries={0,-1,1,2,99,-2,{0,0},{3,0},{-1,-1},{2,0},{4,0},{},{true,0},'x'}
for si,start in ipairs(boundaries) do for ei,stop in ipairs(boundaries) do for _,opt in ipairs({{}, {details=true}, {details=true,hl_name=false,limit=2}, {overlap=true,limit=1}, {limit=0},{limit=-2}}) do
 record('query '..si..':'..ei..' '..vim.inspect(opt),function() local ok,value=pcall(api.nvim_buf_get_extmarks,0,ns,start,stop,opt);return {ok,value} end)
end end end
for _,filter in ipairs({'sign','virt_text','virt_lines','highlight','bad'}) do for _,id in ipairs({ns,other,-1,0,-2,999999}) do record('filter '..filter..' '..id,function()
 local ok,value=pcall(api.nvim_buf_get_extmarks,0,id,0,-1,{type=filter,details=true});return {ok,value}
end) end end
for _,id in ipairs({-1,0,1,2,99,4294967297}) do for _,opt in ipairs({{}, {details=true},{details=true,hl_name=false}}) do record('by id '..id..' '..vim.inspect(opt),function()
 local ok,result=pcall(api.nvim_buf_get_extmark_by_id,0,ns,id,opt);return {ok,result}
end) end end
for _,buf in ipairs({0,-1,999999}) do record('invalid buffer '..buf,function()
 local results={};for _,fn in ipairs({function() return api.nvim_buf_set_extmark(buf,0,0,0,{}) end,function() return api.nvim_buf_get_extmarks(buf,0,0,-1,{}) end,function() return api.nvim_buf_get_extmark_by_id(buf,0,0,{}) end,function() return api.nvim_buf_del_extmark(buf,0,0) end,function() return api.nvim_buf_clear_namespace(buf,0,0,-1) end}) do local ok,value=pcall(fn);results[#results+1]={ok,value} end;return results
end) end
for _,start in ipairs({-1,0,1,3,2147483647}) do for _,stop in ipairs({-1,0,1,4,2147483648}) do record('clear '..start..':'..stop,function()
 reset();api.nvim_buf_set_extmark(0,ns,0,0,{});api.nvim_buf_set_extmark(0,ns,2,0,{});api.nvim_buf_set_extmark(0,other,1,0,{})
 local ok,result=pcall(api.nvim_buf_clear_namespace,0,ns,start,stop);return {ok,result,api.nvim_buf_get_extmarks(0,-1,0,-1,{})}
end) end end
record('delete and replace',function()
 reset();api.nvim_buf_set_extmark(0,ns,0,0,{id=71,virt_text={{'first'}}});api.nvim_buf_set_extmark(0,ns,1,1,{id=71,virt_lines={{{'second'}}},hl_group={'Normal','ErrorMsg'}})
 local before=api.nvim_buf_get_extmark_by_id(0,ns,71,{details=true});return {before,api.nvim_buf_del_extmark(0,ns,71),api.nvim_buf_del_extmark(0,ns,71),api.nvim_buf_get_extmarks(0,ns,0,-1,{})}
end)
record('splice and undo restore',function()
 reset();api.nvim_buf_set_extmark(0,ns,0,1,{id=1,right_gravity=false,end_row=1,end_col=0,invalidate=true});api.nvim_buf_set_extmark(0,ns,0,1,{id=2,right_gravity=true,undo_restore=false})
 api.nvim_buf_set_text(0,0,1,0,1,{'new'});local after=api.nvim_buf_get_extmarks(0,ns,0,-1,{details=true});vim.cmd('undo');local undone=api.nvim_buf_get_extmarks(0,ns,0,-1,{details=true});return {after,undone}
end)
record('scope windows and invalid handle',function()
 local first=api.nvim_get_current_win();vim.cmd('vsplit');local second=api.nvim_get_current_win();vim.cmd('tabnew');local third=api.nvim_get_current_win()
 local observations={};for _,wins in ipairs({{first,third},{second},{}, {first,999999}}) do local ok,value=pcall(api.nvim__ns_set,ns,{wins=wins});observations[#observations+1]={ok,value,api.nvim__ns_get(ns)} end
 api.nvim__ns_set(ns,{});observations[#observations+1]=api.nvim__ns_get(ns);vim.cmd('tabclose!');api.nvim_set_current_win(first);vim.cmd('only!');return observations
end)
record('provider references and replacement',function()
 for i=1,20 do api.nvim_set_decoration_provider(ns,{on_start=function() return true end,on_buf=function() end,on_win=function() return false end,on_line=function() end,on_range=function() return 2,0 end,on_end=function() end,_on_hl_def=function() end,_on_spell_nav=function() return true end,_on_conceal_line=function() return false end}) end
 api.nvim_set_decoration_provider(ns,{});return true
end)
record('debug tree',function() reset();api.nvim_buf_set_extmark(0,ns,0,0,{});return {api.nvim__buf_debug_extmarks(0,true,false),api.nvim__buf_debug_extmarks(0,false,false)} end)
-- Execute ephemeral API branches in an explicitly initialized production state.
local ffi=require('ffi')
ffi.cdef[[typedef struct EObj EObj;typedef struct {size_t size,capacity;EObj *items;} EArray;typedef struct {char *data;size_t size;} EString;typedef struct EPair EPair;typedef struct {size_t size,capacity;EPair *items;} EDict;
struct EObj {int type;union {bool boolean;int64_t integer;double floating;EString string;EArray array;EDict dict;int luaref;} data;};
void api_extmark_fixture_begin(void);EArray api_extmark_fixture_snapshot(void);void api_extmark_fixture_finish(void);void api_free_array(EArray);]]
local fixture=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'))
local function snapshot_value(o)
 if o.type==0 then return vim.NIL elseif o.type==1 then return o.data.boolean elseif o.type==2 then return tonumber(o.data.integer) elseif o.type==4 then return ffi.string(o.data.string.data,o.data.string.size) elseif o.type==5 then local out={};for i=0,tonumber(o.data.array.size)-1 do out[#out+1]=snapshot_value(o.data.array.items[i]) end;return out end
 error('unexpected snapshot Object type '..o.type)
end
for i,opt in ipairs({{hl_group='Normal',end_row=1,end_col=1},{virt_text={{'한',{'Normal','ErrorMsg'}}},virt_text_pos='inline',priority=7,_subpriority=3},{virt_lines={{{'line','Normal'}}},virt_lines_above=true},{conceal='🙂',url='URL',spell=false},{ui_watched=true,virt_text_pos='overlay'},{_subpriority=-1},{_subpriority=65536}}) do record('ephemeral state '..i,function()
 reset();fixture.api_extmark_fixture_begin();opt=vim.deepcopy(opt);opt.ephemeral=true
 local ok,result=pcall(api.nvim_buf_set_extmark,0,ns,0,0,opt);local state=fixture.api_extmark_fixture_snapshot();local values={};for j=0,tonumber(state.size)-1 do values[#values+1]=snapshot_value(state.items[j]) end
 ffi.C.api_free_array(state);fixture.api_extmark_fixture_finish();return {ok,result,values,api.nvim_buf_get_extmarks(0,ns,0,-1,{})}
end) end
for _,arabic in ipairs({false,true})do for _,bidi in ipairs({false,true})do
 vim.o.arabicshape=arabic;vim.o.termbidi=bidi
 for i,conceal in ipairs({'',' ','a','한','🙂','́','á','❤️','👩‍💻','لا',string.rep('́',20),string.char(255),string.char(0xc2),'a\000b'})do
  record('glyph conceal '..tostring(arabic)..'/'..tostring(bidi)..'/'..i,function()
   reset();local ok,value=pcall(api.nvim_buf_set_extmark,0,ns,0,0,{conceal=conceal,end_col=2})
   return {ok,value,api.nvim_buf_get_extmarks(0,ns,0,-1,{details=true})}
  end)
 end
end end
vim.o.arabicshape=true;vim.o.termbidi=false
local function safe(v)
 if type(v)=='string' then return {bytes_hex=v:gsub('.',function(c) return string.format('%02x',c:byte()) end)} end
 if type(v)~='table' then return v end
 if v[true]~=nil then return {api_tag=v[true],api_payload=safe(v[false])} end
 local out={};for k,item in pairs(v) do out[k]=safe(item) end;return out
end
rows=safe(rows)
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'wb'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
