local ffi=require('ffi')
ffi.cdef[[typedef struct MarkerObj MarkerObj;typedef struct{char*data;size_t size;} MarkerString;typedef struct{size_t size,capacity;MarkerObj*items;} MarkerArray;struct MarkerObj{int type;union{bool boolean;int64_t integer;double floating;MarkerString string;MarkerArray array;void*dict[3];int luaref;}data;};MarkerArray reovim_fold_marker_fixture(int,int,int,int,int,int);int reovim_fold_marker_native_layout(void);void api_free_array(MarkerArray);void u_sync(bool);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_fold_marker_native_layout()==1)
local namespace=vim.api.nvim_create_namespace('marker-contract')
local comments={'','// %s','/* %s */','前%s後',' %s ','%s tail','%s%s'}
local markers={'{{{,}}}','BEGIN,END','〔,〕','x,y'}
local linesets={{'plain','middle','last'},{'plain /* unclosed','middle','last'},{'/* {{{2 */ text','middle','/* }}}2 */'},{'á{{{9界','x {{{ }}} {{{0 }}}0','}}} tail'},{'BEGIN2 repeated BEGIN3 END2','middle','END1'},{'〔4界〕3','middle','tail'},{'{{{','{{{2','}}}2 }}}'},{'x7 y7','middle','y'},{'no marker','middle','last'},{'a'..string.char(255)..'{{{2',string.char(0xc3)..'x }}}2','tail'}}
local function run(rust,op,cms,marker,lines,variant)
 vim.cmd('enew!');local buffer=vim.api.nvim_get_current_buf();vim.wo.foldmethod='manual';vim.wo.foldmarker=marker;vim.bo.commentstring=cms;vim.bo.modifiable=true
 vim.api.nvim_buf_set_lines(0,0,-1,false,lines);vim.wo.foldmethod='marker';vim.wo.foldminlines=0;vim.wo.foldlevel=20;vim.fn.foldlevel(1)
 local events={};vim.api.nvim_buf_attach(0,false,{on_lines=function(_,_,_,first,last,newlast,bytes)events[#events+1]={first,last,newlast,bytes}end})
 local marks={};for row=0,#lines-1 do marks[#marks+1]=vim.api.nvim_buf_set_extmark(0,namespace,row,#lines[row+1],{right_gravity=variant%2==1})end
 ffi.C.u_sync(true);local before_tick=vim.api.nvim_buf_get_changedtick(0)
 vim.v.errmsg='';if variant==3 and op==3 then vim.bo.modifiable=false end
 local first=(op==2 and variant==2)and 8 or 1
 local last=op==5 and variant-1 or #lines
 local out=lib.reovim_fold_marker_fixture(rust,op,first,last,variant%2,variant==1 and 1 or 0)
 local meta={};for i=0,tonumber(out.size)-1 do assert(out.items[i].type==2);meta[#meta+1]=tonumber(out.items[i].data.integer)end;ffi.C.api_free_array(out)
 local positions={};for _,mark in ipairs(marks)do positions[#positions+1]=vim.api.nvim_buf_get_extmark_by_id(0,namespace,mark,{})end
 local result={meta,vim.api.nvim_buf_get_lines(0,0,-1,false),events,positions,vim.api.nvim_buf_get_changedtick(0)-before_tick,vim.v.errmsg}
 vim.bo.modifiable=true;ffi.C.u_sync(true);if op~=0 and op~=5 and variant~=1 then vim.cmd('silent! undo');result[#result+1]=vim.api.nvim_buf_get_lines(0,0,-1,false)end
 vim.api.nvim_buf_delete(buffer,{force=true})
 return result
end
local function safe_bytes(value)
 if type(value)=='string' then return {bytes_hex=(value:gsub('.',function(c)return string.format('%02x',c:byte())end))}
 elseif type(value)=='table' then local out={};for k,v in pairs(value)do out[k]=safe_bytes(v)end;return out
 else return value end
end
local rows={}
for op=0,5 do for _,cms in ipairs(comments)do for _,marker in ipairs(markers)do for index,lines in ipairs(linesets)do for variant=0,3 do
 local c=run(0,op,cms,marker,lines,variant);local rust=run(1,op,cms,marker,lines,variant)
 assert(vim.deep_equal(c,rust),op..'/'..cms..'/'..marker..'/'..index..'/'..variant..'\n'..vim.inspect({c,rust}));rows[#rows+1]={op,cms,marker,index,variant,safe_bytes(c)}
end end end end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
