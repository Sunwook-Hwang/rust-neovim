local ffi=require('ffi');ffi.cdef[[int digraph_get(int,int,bool);]]
local rows={}
for _,n in ipairs({'0','1','65','255','769','128578','1114111','1114112','2147483647','00065'})do
 vim.fn.digraph_set('yz','🙂')
 local ok,value=pcall(vim.fn.execute,'digraphs yz '..n)
 rows[#rows+1]={n,ok,value,tonumber(ffi.C.digraph_get(121,122,false))}
end
for _,command in ipairs({'digraphs yz -1','digraphs yz nope','digraphs y','digraphs yz 65 xz 66','digraphs yz 65 xz nope'})do
 local ok,value=pcall(vim.fn.execute,command);rows[#rows+1]={command,ok,tostring(value),tonumber(ffi.C.digraph_get(121,122,false)),tonumber(ffi.C.digraph_get(120,122,false))}
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT)
