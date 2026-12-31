local texts={'','a','ASCII text','0123456789abcdef한글🙂é',('ascii_0123456789_'):rep(16),'한글🙂é','👨‍👩‍👧‍👦','لا',string.char(0xc0,0x80),string.char(0xe2,0x82),string.char(0xf8,0x88,0x80,0x80,0x80)}
for b=1,255 do texts[#texts+1]=('long_ascii_prefix_'):rep(4)..string.char(b)..'é🙂' end
local report={}
local function hex(s)return (s:gsub('.',function(c)return ('%02x'):format(c:byte())end))end
for _,text in ipairs(texts) do
 for _,fn in ipairs({'strchars','strutf16len'}) do
  for _,flag in ipairs({false,true}) do
   local ok,res=pcall(vim.fn[fn],text,flag)
   report[#report+1]={fn..':'..hex(text)..':'..tostring(flag),hex(vim.json.encode({ok,res}))}
  end
  local ok,res=pcall(vim.fn[fn],text)
  report[#report+1]={fn..':'..hex(text)..':default',hex(vim.json.encode({ok,res}))}
 end
end
vim.fn.writefile({vim.json.encode(report)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
