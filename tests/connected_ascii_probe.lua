local report={}
local function hex(s)return (s:gsub('.',function(c)return ('%02x'):format(c:byte())end))end
local function record(label,fn)
 local ok,res=pcall(fn)
 report[#report+1]={label,hex(vim.json.encode({ok,res}))}
end
local texts={'','a','ab','ASCII words',('plain_ascii_'):rep(64),'á','abć🙂','한글👨‍👩‍👧‍👦','a\r\nb','x<CR>y<lt>z','<Leader>x<LocalLeader>','<C-a><S-Tab>','x'..string.char(22)..'<CR>','a'..string.char(0xe2,0x82),'a'..string.char(0xc0,0x80),'a'..string.char(128,254,88)}
for b=1,255 do texts[#texts+1]='ascii_prefix_'..string.char(b)..'é🙂' end
local old=vim.o.cpoptions
vim.g.mapleader='L🙂';vim.g.maplocalleader='local'
for _,cpo in ipairs({'','B','a','aB'}) do
 vim.o.cpoptions=cpo
 for i,text in ipairs(texts) do
  for _,frompart in ipairs({false,true}) do
   for _,dolt in ipairs({false,true}) do
    for _,special in ipairs({false,true}) do
     record('keys:'..cpo..':'..i..':'..tostring(frompart)..':'..tostring(dolt)..':'..tostring(special),function()
      return vim.api.nvim_replace_termcodes(text,frompart,dolt,special)
     end)
    end
   end
  end
 end
end
vim.o.cpoptions=old
for engine=1,2 do
 for i,text in ipairs(texts) do
  for j,repl in ipairs({'plain_ascii_replacement','abć🙂','&',[[\0]],[[\1]],[[pre\1post]],[[\U\1\E]],[[\u\1]],[[\L&\E]],[[\r\n\t\b]],'trailing'..string.char(92),string.char(128,254,88)}) do
   record('sub:'..engine..':'..i..':'..j,function()
    return vim.fn.substitute(text,[[\%#=]]..engine..[[\(.*\)]],repl,'')
   end)
  end
 end
end
for _,text in ipairs(texts) do
 for _,repl in ipairs({'replacement',[[\0]],[[pre\0post]],[[\U\0\E]]}) do
  record('buffer:'..hex(text)..':'..repl,function()
   vim.api.nvim_buf_set_lines(0,0,-1,true,{'prefix '..text,'next '..text,'tail'})
   vim.cmd('%s/\\%#=1prefix\\_.\\{-}tail/'..repl..'/e')
   return vim.api.nvim_buf_get_lines(0,0,-1,true)
  end)
 end
end
vim.fn.writefile({vim.json.encode(report)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
