local texts={
 {name='ascii',text=('0123456789abcdef'):rep(512)},
 {name='mixed',text=(('ascii_prefix_0123456789_'):rep(16)..'한글🙂é'):rep(24)},
 {name='unicode',text=('한글🙂é'):rep(512)},
}
local report={}
for _,case in ipairs(texts) do
 for _,fn in ipairs({'strchars','strutf16len'}) do
  for _,flag in ipairs({false,true}) do
   local expected=vim.fn[fn](case.text,flag)
   local t=vim.uv.hrtime()
   for _=1,5000 do assert(vim.fn[fn](case.text,flag)==expected) end
   report[case.name..'_'..fn..'_'..tostring(flag)]=(vim.uv.hrtime()-t)/1e6
  end
 end
end
vim.fn.writefile({vim.json.encode(report)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
