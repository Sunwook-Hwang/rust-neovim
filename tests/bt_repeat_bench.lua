local report={}
local cases={
 {name='any_ascii',text=('abc123XYZ_'):rep(819),pattern='.*'},
 {name='any_mixed',text=(('abc123XYZ_'):rep(32)..'é한글🙂'):rep(24),pattern='.*'},
 {name='any_unicode',text=('한글🙂é'):rep(512),pattern='.*'},
 {name='set_ascii',text=('abc123XYZ_'):rep(819),pattern='[abc123XYZ_]*'},
 {name='set_negative',text=('abc123XYZ_'):rep(819),pattern='[^qwerty]*'},
 {name='set_unicode',text=('한글🙂é'):rep(512),pattern='[^xyz]*'},
 {name='set_ignorecase',text=('abc123XYZ_'):rep(819),pattern=[[\c[abc123xyz_]*]]},
 {name='set_short',text='abcabc',pattern='[abc]*'},
}
for _,case in ipairs(cases) do
 local pattern=[[\%#=1]]..case.pattern
 local expected=vim.fn.matchend(case.text,pattern)
 local t=vim.uv.hrtime()
 for _=1,1500 do assert(vim.fn.matchend(case.text,pattern)==expected)end
 report[case.name]=(vim.uv.hrtime()-t)/1e6
end
vim.fn.writefile({vim.json.encode(report)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
