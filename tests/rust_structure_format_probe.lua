local records={}
local numbers={'0','1','-1','7','8','9','15','16','255','256','32767','32768','65535','65536','2147483647','-2147483648','4294967295','4294967296','9223372036854775807','-9223372036854775807-1','0xffffffffffffffff'}
for _,spec in ipairs({'d','i','u','o','x','X','b','B'}) do
 for _,modifier in ipairs({'','h','ll'}) do
  for _,flag in ipairs({'','#','+','0'}) do
   for _,width in ipairs({'','24'}) do
    for _,precision in ipairs({'','.0','.8'}) do
     local fmt='%'..flag..width..precision..modifier..spec
     for _,n in ipairs(numbers) do
      local ok,v=pcall(vim.fn.eval,'printf('..vim.fn.string(fmt)..','..n..')')
      records[#records+1]={fmt,n,ok,v}
     end
    end
   end
  end
 end
end
for _,fmt in ipairs({'%2$016x/%1$d','%1$*2$d','%2$.*1$f','%.12e','%.0g','%+24.8f','%#o/%s','%S','%','%0$d','%2$d','%d','%100000000d','%1$d %d'}) do
 for _,args in ipairs({'0,24','-1,0','8,1.23456789','9223372036854775807,0','1,2,3','"한글 😀"','[]'}) do
  local ok,v=pcall(vim.fn.eval,'printf('..vim.fn.string(fmt)..','..args..')')
  records[#records+1]={fmt,args,ok,v}
 end
end
vim.fn.writefile({vim.json.encode(records)},assert(os.getenv('REOVIM_REPORT')))
vim.cmd('qa!')
