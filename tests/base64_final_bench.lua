-- Production Lua codec binding inclusive timing; no UI or reconstructed kernel.
local rows={}
for _,length in ipairs({0,1,2,3,64,4096,65536,1048576})do
 local seed='a'..string.char(0)..'한🙂á'
 local text=seed:rep(math.ceil(length/#seed)):sub(1,length)
 local rounds=math.max(16,math.floor(1048576/math.max(length,16)))
 local encoded=vim.base64.encode(text);assert(#encoded==math.ceil(length/3)*4)
 assert(vim.base64.decode(encoded)==text)
 local start=vim.uv.hrtime();local checksum=0
 for i=1,rounds do checksum=checksum+#vim.base64.encode(text) end
 rows[#rows+1]={label='base64_'..length,rounds=rounds,ns=(vim.uv.hrtime()-start)/rounds,checksum=checksum}
end
local f=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
