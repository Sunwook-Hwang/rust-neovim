local inputs={
 {name='ascii',text=('0123456789abcdef'):rep(512)},
 {name='mixed',text=(('ascii_prefix_0123456789_'):rep(16)..'한글🙂'):rep(24)},
 {name='unicode',text=('한글🙂é'):rep(512)},
}
local report={}
for _,case in ipairs(inputs) do
 local text=case.text
 local repeats=case.name=='unicode' and 20000 or 5000
 local points,units=vim._str_utfindex(text)
 assert(vim._str_byteindex(text,points,false)==#text)
 assert(vim._str_byteindex(text,units,true)==#text)
 local t=vim.uv.hrtime()
 for _=1,repeats do local p,u=vim._str_utfindex(text);assert(p==points and u==units) end
 report[case.name..'_count']=(vim.uv.hrtime()-t)/1e6
 t=vim.uv.hrtime()
 for _=1,repeats do assert(vim._str_byteindex(text,units,true)==#text) end
 report[case.name..'_index']=(vim.uv.hrtime()-t)/1e6
end
vim.fn.writefile({vim.json.encode(report)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
