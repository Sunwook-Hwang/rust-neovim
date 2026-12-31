-- User-provided numeric overflow must report an error without aborting the editor.
local ffi=require('ffi');ffi.cdef[[void u_sync(bool);]]
local records={}
for _,number in ipairs({'2147483648','4294967295','9223372036854775807','9223372036854775808','18446744073709551615','99999999999999999999',string.rep('9',512)})do
 vim.fn.digraph_set('xz','🙂')
 local ok,result=pcall(vim.fn.execute,'digraphs xz '..number)
 assert(not ok and tostring(result):find('E39:',1,true),tostring(result))
 assert(vim.fn.digraph_get('xz')=='🙂','overflow must preserve the existing entry')
 local command_ok=pcall(vim.fn.execute,'digraphs xy 65')
 assert(command_ok and vim.fn.digraph_get('xy')=='A','editor must accept the next command')
 records[#records+1]={number,ok,tostring(result),vim.fn.digraph_get('xz'),vim.fn.digraph_get('xy')}
end
vim.api.nvim_buf_set_lines(0,0,-1,true,{'before'});ffi.C.u_sync(true);vim.cmd('normal! Aafter');ffi.C.u_sync(true);vim.cmd('undo');assert(vim.api.nvim_get_current_line()=='before')
vim.fn.writefile({vim.json.encode(records)},vim.env.REOVIM_REPORT)
