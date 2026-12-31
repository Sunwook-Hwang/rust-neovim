local rows={}
local specs={'d','i','ld','lld','zd','u','lu','llu','zu','x','b','p','c','s','S','f','g','*','q'}
for _,a in ipairs(specs) do for _,b in ipairs(specs) do
 local expr="printf('%1$"..a.."/%1$"..b.."',42)"
 local ok,v=pcall(vim.api.nvim_eval,expr)
 rows[#rows+1]={expr=expr,ok=ok,value=tostring(v)}
end end
for _,expr in ipairs({"printf('%4096$s','x')","printf('%1$*1$d',4)","printf('%2$*1$s',4,'한é')","printf('%1$d:%1$i',42)","printf('%0$d',42)","printf('%99999999999999999999999999d',42)","printf('%1$s/%1$lld','한é')"}) do
 local ok,v=pcall(vim.api.nvim_eval,expr);rows[#rows+1]={expr=expr,ok=ok,value=tostring(v)}
end
vim.fn.writefile({vim.json.encode(rows)},os.getenv('REOVIM_REPORT'))
