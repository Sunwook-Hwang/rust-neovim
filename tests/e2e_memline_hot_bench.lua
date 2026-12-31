local ffi=require('ffi')
ffi.cdef[[extern void *curbuf;char *ml_get_buf(void *,int);char *ml_get_buf_mut(void *,int);int ml_get_buf_len(void *,int);]]
local rows,contracts={},{};local loops=tonumber(os.getenv('ML_HOT_LOOPS'))or 100000;local sink=0
local function bench(name,fn)
 for i=1,1000 do sink=sink+fn(i)end
 local t=vim.uv.hrtime();for i=1,loops do sink=sink+fn(i)end
 rows[#rows+1]={condition=name,ns=(vim.uv.hrtime()-t)/loops}
end
for _,text in ipairs({{'empty',''},{'ascii','hello world'},{'unicode','a界🙂é'},{'long',string.rep('a界🙂é ',256)}})do
 vim.api.nvim_buf_set_lines(0,0,-1,true,{text[2],'tail'})
 local b=ffi.C.curbuf
 for _,n in ipairs({-1,0,1,2,1})do local p=ffi.C.ml_get_buf(b,n);contracts[#contracts+1]={text[1],n,ffi.string(p),ffi.C.ml_get_buf_len(b,n)}end
 for _,mode in ipairs({'hot','normalized','alternating'})do
  bench(text[1]..'/'..mode..'/ml_get_buf',function(i)local n=mode=='normalized'and 0 or mode=='alternating'and(i%2+1)or 1;local p=ffi.C.ml_get_buf(b,n);return tonumber(p[0])end)
  bench(text[1]..'/'..mode..'/ml_get_buf_len',function(i)local n=mode=='normalized'and 0 or mode=='alternating'and(i%2+1)or 1;return ffi.C.ml_get_buf_len(b,n)end)
 end
 local p=ffi.C.ml_get_buf_mut(b,1);p[0]=p[0];contracts[#contracts+1]={text[1],'mutable',ffi.string(ffi.C.ml_get_buf(b,1))}
 vim.api.nvim_buf_set_lines(0,0,1,true,{'changed'});contracts[#contracts+1]={text[1],'changed',ffi.string(ffi.C.ml_get_buf(b,1))}
end
assert(sink>=0);io.stdout:write(vim.json.encode({rows=rows,contracts=contracts,loops=loops}));vim.cmd('qa!')
