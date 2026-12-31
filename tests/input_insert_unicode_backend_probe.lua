-- ON-only exhaustive comparison with the existing production Unicode backend.
jit.off()
local ffi=require('ffi')
ffi.cdef[[unsigned reovim_unicode_property(int);unsigned reovim_input_unicode_property(int);]]
local count,sum=0,0
local function check(c)
 local original=tonumber(ffi.C.reovim_unicode_property(c));local actual=tonumber(ffi.C.reovim_input_unicode_property(c))
 assert(original==actual,'Unicode property mismatch at '..c);count=count+1;sum=sum+actual
end
for c=0,0x10ffff do check(c)end
for _,c in ipairs({-2147483648,-1,0x110000,2147483647})do check(c)end
io.stdout:write(vim.json.encode({count=count,checksum=sum}))
