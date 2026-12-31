local root = vim.fn.tempname()
vim.fn.mkdir(root)
local reports = {}
local file = root .. '/input'
local uv = vim.uv
local function check(enc, bytes, bad)
  local fd = assert(uv.fs_open(file, 'w', 384))
  assert(uv.fs_write(fd, bytes, 0) == #bytes)
  assert(uv.fs_close(fd))
  vim.cmd('silent! bwipeout!')
  local args = type(enc) == 'table' and '' or ' ++enc=' .. enc
  if type(enc)=='table' then vim.o.fileencodings=table.concat(enc, ',') end
  vim.v.errmsg = ''
  local ok, err = pcall(vim.cmd, 'silent edit!' .. args .. ' ++bad=' .. bad .. ' ' .. vim.fn.fnameescape(file))
  local lines = vim.api.nvim_buf_get_lines(0,0,-1,true)
  local sizes = {}
  local hash = {}
  for i,line in ipairs(lines) do
    sizes[i] = #line
    -- Hex before sha256 so embedded NUL and invalid UTF-8 remain observable.
    local hex = line:gsub('.',function(c) return string.format('%02x',string.byte(c)) end)
    hash[i] = vim.fn.sha256(hex)
  end
  reports[#reports+1] = {ok,ok and '' or tostring(err):match('E%d+'),vim.bo.fileencoding,
                        vim.bo.endofline,vim.bo.bomb,sizes,hash}
end
local function encoded_unit(n,width,little)
  local b={}
  for i=1,width do
    b[little and i or width+1-i]=string.char(n%256)
    n=math.floor(n/256)
  end
  return table.concat(b)
end
for _, enc in ipairs({'ucs-2le','ucs-2be','utf-16le','utf-16be','ucs-4le','ucs-4be'}) do
  local w=enc:find('4') and 4 or 2
  local le=enc:sub(-2)=='le'
  local function unit(n) return encoded_unit(n,w,le) end
  local astral=enc:find('utf%-16') and unit(0xd83d)..unit(0xde80) or unit(w==4 and 0x1f680 or 0xc774)
  for _,boundary in ipairs({0,8191,16383,32767}) do
    local text=unit(0x41):rep(boundary)..astral..unit(0x0a)..unit(0x0)..unit(0x03a9)
    check(enc,text,'keep')
    for _,bad in ipairs({'drop','?'}) do check(enc,text..'x',bad) end
  end
end
for _,enc in ipairs({'utf-8','latin1','cp1252','shift-jis',{'utf-8','latin1'}}) do
  for _,prefix in ipairs({0,8191,65535}) do
    for _,tail in ipairs({'한글\n🚀',string.char(0xff,0x61,0xe2,0x82),'\0x\r\na'}) do
      for _,bad in ipairs({'drop','keep','?'}) do
        check(enc,string.rep('a',prefix)..tail,bad)
      end
    end
  end
end
vim.fn.delete(root,'rf')
vim.fn.writefile({vim.json.encode(reports)},assert(vim.env.REOVIM_REPORT))
