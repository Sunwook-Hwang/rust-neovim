local api = vim.api
local rows, events = {}, {}
local group = api.nvim_create_augroup('FileReadProbe', {})
local function write(name, data)
  local fd = assert(io.open(name, 'wb'))
  assert(fd:write(data))
  fd:close()
end
local function event(names, pattern, callback)
  api.nvim_create_autocmd(names, { group=group, pattern=pattern, callback=callback })
end
local function reset()
  api.nvim_clear_autocmds({group=group})
  vim.cmd('silent! bwipeout!')
  vim.cmd('enew!')
  vim.o.cpoptions = 'aABceFs'
  vim.o.fileencodings = 'ucs-bom,utf-8,latin1'
  vim.o.fileformats = 'unix,dos'
  vim.o.shortmess = ''
  vim.bo.swapfile = false
  events = {}
end
local function run(label, cmd)
  local ok, err = pcall(vim.cmd, cmd)
  local pos = function(mark)
    local p=vim.fn.getpos(mark)
    return {p[2], p[3]}
  end
  rows[#rows+1] = {label,ok,ok and '' or tostring(err):match('E%d+') or 'throw',
    vim.fn.expand('%:t'), api.nvim_buf_get_lines(0,0,-1,false), vim.bo.fileformat,
    vim.bo.fileencoding, vim.bo.binary, vim.bo.endofline, vim.bo.endoffile, vim.bo.bomb,
    vim.bo.readonly, vim.bo.modified, pos("'["), pos("']"),pos('.'), vim.deepcopy(events)}
end
local observe={'BufReadPre','BufReadPost','FileReadPre','FileReadPost','BufNewFile','FileType'}
local function trace()
  event(observe,'*',function(a)
    events[#events+1] = {a.event, vim.fn.fnamemodify(a.match,':t'),
      api.nvim_buf_line_count(0), vim.fn.line("'["), vim.fn.line("']")}
  end)
end
write('normal.data','alpha\nbeta\nlast')
write('dos.data','a\r\nb\r\n\026')
write('byte.data','a\255b\n')
for _,ff in ipairs({'unix','dos','mac'}) do
  for _,fname in ipairs({'normal.data','dos.data','byte.data'}) do
    reset(); trace()
    run('edit/'..ff..'/'..fname,'edit ++ff='..ff..' '..fname)
    run('read/'..ff..'/'..fname,'1read '..fname)
  end
end
reset();trace();run('missing','edit newly-created.data')
reset();trace();run('missing-parent','edit no-such-parent/file')
vim.fn.mkdir('read-dir')
reset();trace();run('directory','0read read-dir')
reset();trace();run('trailing-slash','0read read-dir/')
reset();trace();run('long-name','0read '..string.rep('q',4200))
reset();trace();run('missing-read','0read file-that-is-absent')
reset();trace()
event('BufReadCmd','intercepted',function()
  events[#events+1]={'intercept',vim.fn.line("'[")}
  api.nvim_buf_set_lines(0,0,-1,false,{'custom content'})
end)
run('readcmd','edit intercepted')
reset();trace()
event('FileReadCmd','custom',function()
  local i=vim.fn.line("'[")
  vim.fn.append(i,'file read cmd')
end)
run('filereadcmd','0read custom')
reset();trace()
write('pre.data','original\n')
event('BufReadPre','pre.data',function()
  write('pre.data','from\r\npre\r\n')
  vim.o.fileformats='dos'
end)
run('pre-reopen','edit pre.data')
reset();trace()
write('pre-delete.data','gone\n')
event('BufReadPre','pre-delete.data',function() os.remove('pre-delete.data') end)
run('pre-delete','edit pre-delete.data')
reset();trace()
event('BufReadPost','normal.data',function() vim.bo.filetype='readprobe' end)
run('post-filetype','edit normal.data')
reset();trace()
event('BufReadPost','normal.data',function() error('post interrupt') end)
run('post-error','edit normal.data')
reset();trace()
vim.o.cpoptions=vim.o.cpoptions..'f'
run('assign-name','0read normal.data')
reset();trace()
vim.cmd('silent edit normal.data')
vim.fn.setpos("'[",{0,2,1,0})
vim.fn.setpos("']",{0,3,1,0})
run('locked-marks','lockmarks 1read dos.data')
reset();trace()
run('read-edit','0read ++edit ++enc=latin1 byte.data')
reset();trace()
run('binary','edit ++bin dos.data')
reset();trace()
run('forced-new-encoding','edit ++enc=latin1 just-created.data')
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
