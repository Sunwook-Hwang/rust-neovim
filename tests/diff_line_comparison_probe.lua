-- Compare highlights and block edges after editing matching lines at both ends.
local api, rows = vim.api, {}
local function bytes(hex) return (hex:gsub('..', function(c) return string.char(tonumber(c,16)) end)) end
local cases = {
  {'A B','a  b'},{'x\ty','x y'},{'a  b','ab'},{'a','a\t'},
  {' ','word'},{'',' '},{'a\0b','a b'},{'Äpfel','äpfel'},{'Σ','ς'},
  {'á','Á'},{'á','à'},{'ß','SS'},{'İ','i'},{'😀x','😀X'},{'لام','لآم'},
  {bytes('ff61'),bytes('ff41')},{bytes('c08061'),bytes('c08041')},
}
local windows, buffers = {}, {}
for index = 1,3 do
  if index > 1 then vim.cmd.vnew() end
  windows[index] = api.nvim_get_current_win()
  buffers[index] = api.nvim_get_current_buf()
  vim.cmd.diffthis()
end
local function state(win, line)
  return api.nvim_win_call(win,function()
    local marks = {}
    for i=1,#vim.fn.getline(line)+1 do
      marks[i]=vim.fn.synIDattr(vim.fn.diff_hlID(line,i),'name')
    end
    return {vim.fn.diff_filler(line), marks}
  end)
end
for _,flags in ipairs({'','icase','iwhite','iwhiteall','iwhiteeol','iblank','icase,iwhite','icase,iwhiteall','icase,iwhiteeol'}) do
  vim.o.diffopt='internal,filler,inline:simple'..(flags=='' and '' or ','..flags)
  local lines={{'start'},{'start'},{'start'}}
  for i, pair in ipairs(cases) do
    for slot=1,3 do
      table.insert(lines[slot],slot==2 and pair[2] or pair[1])
      table.insert(lines[slot],'separator'..i)
    end
  end
  for i,buf in ipairs(buffers) do api.nvim_buf_set_lines(buf,0,-1,false,lines[i]) end
  vim.cmd.diffupdate()
  for i,pair in ipairs(cases) do
    local line=2*i
    rows[#rows+1]={flags,i,state(windows[1],line),state(windows[2],line),state(windows[3],line)}
    -- Exercise equal-edge trimming while the next line remains unchanged.
    api.nvim_buf_set_lines(buffers[2],line-1,line,false,{pair[1]})
    rows[#rows+1]={flags,i,'edited',state(windows[2],line)}
  end
end
vim.fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
