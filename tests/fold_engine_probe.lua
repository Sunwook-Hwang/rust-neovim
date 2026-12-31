-- Paired function contracts with actual buffers and shared foldexpr reentry state.
local ffi=require('ffi')
ffi.cdef[[typedef struct EngineObj EngineObj;typedef struct{char*data;size_t size;} EngineString;typedef struct{size_t size,capacity;EngineObj*items;} EngineArray;struct EngineObj{int type;union{bool boolean;int64_t integer;double floating;EngineString string;EngineArray array;void*dict[3];int luaref;}data;};EngineArray reovim_fold_engine_fixture(int,int,int,int,int,int);int reovim_fold_engine_native_layout(void);void api_free_array(EngineArray);extern int disable_fold_update;]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));assert(lib.reovim_fold_engine_native_layout()==1)
vim.cmd([[
function! ReovimEngineFoldExpr()
 let n=v:lnum
 let previous=foldlevel(n-1)
 call add(g:engine_fold_prev,[n,previous])
 if n==1 | return 0 | endif
 if n%9==2 | return '>2' | endif
 if n%9==7 | return '<2' | endif
 if n%9==0 | return -1 | endif
 return n%7==0 ? previous : 1
endfunction
]])
local expressions={
 'v:lnum % 8 < 3 ? 2 : (v:lnum % 8 == 3 ? -1 : 0)',
 "v:lnum % 8 == 1 ? 'a1' : (v:lnum % 8 == 5 ? 's1' : '=')",
 "v:lnum % 8 == 2 ? '>2' : (v:lnum % 8 == 7 ? '<2' : 1)",
 'v:lnum == 1 || v:lnum == line("$") ? -1 : (v:lnum % 5 == 0 ? -1 : 2)',
 'v:lnum % 4 == 0 ? 25 : (v:lnum % 4 == 1 ? 0 : 1)',
 'ReovimEngineFoldExpr()',
}
local function convert(value)
 if value.type==1 then return value.data.boolean elseif value.type==2 then return tonumber(value.data.integer)
 elseif value.type==5 then local out={};for i=0,tonumber(value.data.array.size)-1 do out[#out+1]=convert(value.data.array.items[i])end;return out else error('unexpected engine fixture object')end
end
local function run(rust,method,pattern,variant,op)
 vim.cmd('silent! diffoff!');vim.cmd('silent! only!');vim.cmd('enew!');local buffer=vim.api.nvim_get_current_buf()
 vim.g.engine_fold_prev={};vim.wo.foldmethod='manual';vim.wo.foldenable=variant%3~=2;vim.wo.foldmarker=pattern%2==0 and '〔,〕'or '{{{,}}}';vim.wo.foldminlines=0;vim.wo.foldlevel=2;vim.wo.foldnestmax=pattern==5 and 1 or 20;vim.wo.foldignore='#';vim.bo.shiftwidth=4;vim.bo.tabstop=8
 local lines={}
 for i=1,32 do
  local indent=string.rep(' ',(i%10<3 and 3 or i%10<7 and 2 or 0)*4)
  lines[i]=i%7==0 and ''or(i%11==0 and '  # ignored'or indent..'line '..i)
 end
 if method=='marker'then
  local start=pattern%2==0 and '〔'or '{{{';local ending=pattern%2==0 and '〕'or '}}}'
  lines[2]='one '..start;lines[4]='nested '..start..'3';lines[9]='close '..ending..'3';lines[15]='outer '..ending;lines[19]='one '..start..'2';lines[29]='close '..ending..'2'
 elseif method=='syntax'then
  lines[2]='BEGIN';lines[6]='inner';lines[11]='outer';lines[16]='END';lines[20]='BEGIN';lines[29]='END'
 end
 vim.api.nvim_buf_set_lines(0,0,-1,false,lines);vim.wo.foldexpr=expressions[pattern];vim.wo.foldmethod=method
 if method=='syntax'then vim.cmd('syntax clear');vim.cmd('syntax region FoldEngineOuter start=/BEGIN/ end=/END/ fold contains=FoldEngineInner');vim.cmd('syntax region FoldEngineInner start=/inner/ end=/outer/ contained fold')
 elseif method=='diff'then
  vim.cmd('vnew');local otherlines=vim.deepcopy(lines);otherlines[8]='different';otherlines[21]='also different';vim.api.nvim_buf_set_lines(0,0,-1,false,otherlines);vim.cmd('diffthis');vim.cmd('wincmd p');vim.cmd('diffthis');vim.wo.scrollbind=true;vim.cmd('diffupdate')
 end
 vim.fn.foldlevel(1)
 if variant%2==1 then pcall(vim.cmd,'silent! 4foldopen!')end
 -- Preserve the old tree until the selected engine gets the pending text change.
 ffi.C.disable_fold_update=1
 local replacement=method=='marker'and 'removed marker'or method=='syntax'and 'END'or string.rep(' ',pattern*4)..'changed'
 vim.api.nvim_buf_set_lines(0,7,9,false,{replacement,pattern%2==0 and ''or 'lower'})
 ffi.C.disable_fold_update=0
 vim.g.engine_fold_prev={};vim.v.errmsg=''
 local first,last=variant==2 and 35 or variant==3 and 20 or variant==0 and 1 or 8,variant==2 and 48 or variant==3 and 10 or variant==0 and 32 or 18
 local out=lib.reovim_fold_engine_fixture(rust,op,first,last,variant==4 and 3 or 0,variant==5 and 1 or 0)
 local values={};for i=0,tonumber(out.size)-1 do values[#values+1]=convert(out.items[i])end;ffi.C.api_free_array(out)
 local result={values,vim.deepcopy(vim.g.engine_fold_prev),vim.v.errmsg,vim.api.nvim_buf_get_lines(0,0,-1,false)}
 vim.cmd('silent! diffoff!');vim.cmd('silent! only!');vim.api.nvim_buf_delete(buffer,{force=true})
 return result
end
local rows={}
for _,method in ipairs({'indent','expr','marker','syntax','diff'})do for pattern=1,6 do for variant=0,5 do for op=0,2 do
 local c=run(0,method,pattern,variant,op);local rust=run(1,method,pattern,variant,op)
 assert(vim.deep_equal(c,rust),method..'/'..pattern..'/'..variant..'/'..op..'\n'..vim.inspect({c,rust}));rows[#rows+1]={method,pattern,variant,op,c}
end end end end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
