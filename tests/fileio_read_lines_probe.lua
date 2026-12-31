local cases={
  '', '\n','\r','\r\n','a\n','a\rb','a\r\nb\n','a\rb\rc\nd',
  'first\0second\nnext\0','first\0second\rnext\nlast\r','\r\r\n\r\n\r',
  string.rep('a',65535)..'\r\nnext\n',string.rep('line\r\n',17000)..'mixed\n',
  string.rep('z',1100000)..'\nend\0',
}
local rows={}
local enc=vim.base64.encode
local function capture(id,ffs,force)
  local lines=vim.api.nvim_buf_get_lines(0,0,-1,false)
  local sample=#lines<7 and #lines[1]<400 and enc(vim.mpack.encode(lines)) or vim.fn.sha256(enc(vim.mpack.encode(lines)))
  rows[#rows+1]={id,ffs,force,vim.bo.fileformat,vim.bo.endofline,vim.bo.endoffile,#lines,sample}
end
for i,content in ipairs(cases) do
 local name='read-lines-'..i
 local f=assert(io.open(name,'wb'));assert(f:write(content));f:close()
 for _,ffs in ipairs({'unix','dos','mac','dos,unix','unix,dos,mac','mac,dos,unix',''}) do
  vim.o.fileformats=ffs
  for _,force in ipairs({'',' ++ff=unix',' ++ff=dos',' ++ff=mac'}) do
   vim.cmd('silent edit!'..force..' '..name)
   capture(i,ffs,force)
  end
 end
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
