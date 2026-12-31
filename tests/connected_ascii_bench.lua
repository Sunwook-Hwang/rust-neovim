local report={}
local function bench(name,n,fn)
 local expected=fn()
 local start=vim.uv.hrtime()
 for _=1,n do assert(fn()==expected) end
 report[name]=(vim.uv.hrtime()-start)/1e6
end
local ascii=('ascii_plain_0123456789_'):rep(384)
local mixed=(('ascii_prefix_'):rep(32)..'é한글🙂'):rep(16)
local unicode=('한글🙂é'):rep(512)
for _,case in ipairs({{name="ascii",text=ascii},{name="mixed",text=mixed},{name="unicode",text=unicode}}) do
 local name,text=case.name,case.text
 bench('keys_'..name,2000,function()return vim.api.nvim_replace_termcodes(text,true,true,true)end)
 bench('literal_'..name,2000,function()return vim.fn.substitute('a','a',text,'')end)
 bench('capture_'..name,2000,function()return vim.fn.substitute(text,[[\%#=1\(.*\)]],[[pre\1post]],'')end)
end
local tokens=('plain<C-a>é<CR>'):rep(256)
bench('keys_tokens',2000,function()return vim.api.nvim_replace_termcodes(tokens,true,true,true)end)
bench('capture_case',2000,function()return vim.fn.substitute(ascii,[[\%#=1\(.*\)]],[[\U\1\E]],'')end)
vim.fn.writefile({vim.json.encode(report)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
