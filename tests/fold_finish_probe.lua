local ffi=require('ffi')
ffi.cdef[[typedef struct FinishObj FinishObj;typedef struct{char*data;size_t size;}FinishString;typedef struct{size_t size,capacity;FinishObj*items;}FinishArray;struct FinishObj{int type;union{bool boolean;int64_t integer;double floating;FinishString string;FinishArray array;void*dict[3];int luaref;}data;};FinishArray reovim_fold_finish_fixture(int,int,int,int,int);int reovim_fold_finish_native_layout(void);void api_free_array(FinishArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_fold_finish_native_layout()==1)
local function convert(v)
 if v.type==1 then return v.data.boolean elseif v.type==2 then return tonumber(v.data.integer) elseif v.type==4 then return ffi.string(v.data.string.data,v.data.string.size) elseif v.type==5 then local a={};for i=0,tonumber(v.data.array.size)-1 do a[#a+1]=convert(v.data.array.items[i])end;return a else error('unexpected fixture value')end
end
local function run(rust,method,variant,op,line,fail)
 vim.cmd('enew!');local buffer=vim.api.nvim_get_current_buf();vim.wo.foldmethod='manual';vim.wo.foldenable=variant%4~=2;vim.wo.foldminlines=0;vim.wo.foldlevel=variant%4;vim.o.selection=({'old','inclusive','exclusive'})[variant%3+1];vim.wo.foldmarker='{{{,}}}'
 local lines={};for i=1,24 do lines[i]=(i>=2 and i<=20 and '    'or '')..'αβ '..i end
 if method=='marker'then lines[2]='αβ {{{';lines[5]='nested {{{';lines[12]='inner }}}';lines[20]='outer }}}'end
 vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
 if method=='manual'then vim.cmd('2,20fold');vim.cmd('5,12fold');vim.cmd('7,9fold')elseif method=='expr'then vim.wo.foldexpr='v:lnum>=2 && v:lnum<=20 ? (v:lnum>=5 && v:lnum<=12 ? 2 : 1) : 0'end
 vim.wo.foldmethod=method;vim.fn.foldlevel(2)
 if variant%3==1 then pcall(vim.cmd,'2foldopen!')elseif variant%3==2 then pcall(vim.cmd,'5foldclose')end
 vim.v.errmsg=''
 local a=lib.reovim_fold_finish_fixture(rust,op,line,variant,fail);local result={};for i=0,tonumber(a.size)-1 do result[#result+1]=convert(a.items[i])end;ffi.C.api_free_array(a);result[#result+1]=vim.v.errmsg
 vim.api.nvim_buf_delete(buffer,{force=true});return result
end
local rows={}
for _,method in ipairs({'manual','indent','expr','marker'})do for variant=0,9 do for op=0,8 do
 local line=({-1,0,2,7,12,20,24,25,1,5})[variant+1];local fails=op>=5 and {-1,0,3,20,100}or {-1}
 for _,fail in ipairs(fails)do local c=run(0,method,variant,op,line,fail);local rust=run(1,method,variant,op,line,fail);assert(vim.deep_equal(c,rust),method..'/'..variant..'/'..op..'/'..fail..'\n'..vim.inspect({c,rust}));rows[#rows+1]={method,variant,op,line,fail,c}end
end end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
