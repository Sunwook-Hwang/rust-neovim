local ffi=require('ffi')
ffi.cdef[[
int get_fio_flags(const char *);
bool need_conversion(const char *);
]]
local C,rows=ffi.C,{}
for _,enc in ipairs({'','utf-8','UTF-8','utf8','unicode','ucs-2','ucs-2be','ucs-2le',
                     'ucs-4','ucs-4le','ucs-4be','utf-16','utf-16le','utf-16be','latin1',
                     'iso-8859-1','ansi','cp1252','euc-jp','default','ucs-bom','not-an-encoding'}) do
 rows[#rows+1]={'flags',enc,C.get_fio_flags(enc),C.need_conversion(enc)}
end
local contents={
  plain='a\nb\n', utf8='\239\187\191a\nb\n',short='\239\187',utf16be='\254\255\0a\0\n',
  utf16le='\255\254a\0\n\0', ucs4be='\0\0\254\255\0\0\0a\0\0\0\n',
  ucs4le='\255\254\0\0a\0\0\0\n\0\0\0',broken='a\n\255b\r\n', dos='a\r\nb\r\n',
  mac='a\rb\r'
}
local function hex(s) return (s:gsub('.',function(c)return ('%02x'):format(c:byte())end)) end
vim.o.hidden=true
for _,name in ipairs({'plain','utf8','short','utf16be','utf16le','ucs4be','ucs4le','broken','dos','mac'}) do
  local f=assert(io.open(name,'wb'));f:write(contents[name]);f:close()
  for _,fencs in ipairs({'ucs-bom,utf-8,latin1', 'ucs-2le,ucs-2,latin1', 'utf-8,latin1', ''}) do
    vim.o.fileencodings=fencs
    for _,opts in ipairs({'','++enc=latin1','++bin','++nobin ++ff=dos'}) do
      local ok,err=pcall(vim.cmd,'silent edit! '..opts..' '..name)
      local lines={}
      for _,line in ipairs(vim.api.nvim_buf_get_lines(0,0,-1,false)) do lines[#lines+1]=hex(line) end
      rows[#rows+1]={name,fencs,opts,ok,tostring(err):match('E%d+') or '',
                     vim.bo.fileencoding,vim.bo.fileformat,vim.bo.binary,vim.bo.bomb,vim.bo.endofline,lines}
    end
  end
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
