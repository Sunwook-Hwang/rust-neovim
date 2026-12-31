local ffi=require('ffi')
ffi.cdef[[typedef struct FoldObj FoldObj;typedef struct{char*data;size_t size;} FoldString;typedef struct{size_t size,capacity;FoldObj *items;} FoldArray;struct FoldObj{int type;union{bool boolean;int64_t integer;double floating;FoldString string;FoldArray array;void *dict[3];int luaref;}data;};FoldArray reovim_fold_tree_fixture(int,int,int,int);int reovim_fold_native_layout(void);void api_free_array(FoldArray);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_fold_native_layout()==1)
local function convert(v)
 if v.type==2 then return tonumber(v.data.integer)elseif v.type==1 then return v.data.boolean elseif v.type==5 then local out={};for i=0,tonumber(v.data.array.size)-1 do out[#out+1]=convert(v.data.array.items[i])end;return out else error('unexpected fold fixture object')end
end
local function run(rust,scenario,count,variant)
 local a=lib.reovim_fold_tree_fixture(rust,scenario,count,variant);local out={};for i=0,tonumber(a.size)-1 do out[#out+1]=convert(a.items[i])end;ffi.C.api_free_array(a);return out
end
local rows={}
for scenario=0,37 do for _,count in ipairs({0,1,2,7,16,31,128})do for variant=0,8 do
 local trace=assert(io.open(os.getenv('REOVIM_REPORT')..'.phase','w'));trace:write(scenario..'/'..count..'/'..variant..'/C');trace:close();local c=run(0,scenario,count,variant);local trace=assert(io.open(os.getenv('REOVIM_REPORT')..'.phase','w'));trace:write(scenario..'/'..count..'/'..variant..'/Rust');trace:close();local rust=run(1,scenario,count,variant);assert(vim.deep_equal(c,rust),scenario..'/'..count..'/'..variant..'\n'..vim.inspect({c,rust}));assert(rust[#rust]==rust[#rust-1],'fold allocation leak');rows[#rows+1]={scenario,count,variant,rust[#rust],#rust}
end end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close()
