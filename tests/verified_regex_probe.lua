-- Case folding across ASCII, Unicode, combining and invalid byte boundaries.
local chars={'K','k','K','S','s','ſ','É','é','İ','i','ß','ẞ','한','🙂','é','€','𐀀',string.char(0xe2),string.char(0xf0,0x90,0x80),string.char(0xfc,0x80,0x80,0x80,0x80),string.char(0xc0,0x80),string.char(0xed,0xa0,0x80),string.char(0xf8,0x88,0x80,0x80,0x80),string.char(0xe2,0x82),string.char(0xff)}
local report={}
local function hex(s) return (s:gsub('.',function(c)return ('%02x'):format(c:byte())end)) end
for _,engine in ipairs({1,2}) do
  for _,a in ipairs(chars) do
    for _,b in ipairs(chars) do
      for _,suffix in ipairs({'','x','́'}) do
        for _,flag in ipairs({'\\c','\\C'}) do
          local pattern=('\\%%#=%d%s\\Vx%s%s'):format(engine,flag,a,suffix)
          local text='xx'..b..suffix..' trailing'
          local ok,result=pcall(vim.fn.matchstrpos,text,pattern)
          if ok then report[#report+1]={hex(result[1]),result[2],result[3]} else report[#report+1]={tostring(result)} end
        end
      end
    end
  end
end
vim.fn.writefile({vim.json.encode(report)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
