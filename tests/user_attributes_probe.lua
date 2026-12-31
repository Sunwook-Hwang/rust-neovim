-- User command attribute parser metadata/errors; isolated headless contract probe.
local rows={}
for _,attrs in ipairs({'','-bang','-b','-buffer','-register','-keepscript','-bar','-nargs=0','-nargs=1','-nargs=*','-nargs=?','-nargs=+','-nargs=3','-nargs','-range','-range=%','-range=17','-range=-1','-range=','-range=x','-count','-count=','-count=-1','-count=17','-count=12x','-count=1 -range=2','-range=1 -count=2','-complete','-complete=file','-complete=buffer','-complete=dir','-complete=custom,Func','-complete=customlist,','-complete=file,Func','-complete=unknown','-addr','-addr=lines','-addr=buffers','-addr=arguments','-addr=loaded_buffers','-addr=tabs','-addr=windows','-addr=quickfix','-addr=other','-addr=unknown','-unknown','-BANG','-COMPLETE=file'})do
 pcall(vim.cmd,'delcommand RustAttr')
 local ok,err=pcall(vim.cmd,'command! '..attrs..' RustAttr echo 1')
 rows[#rows+1]={attrs,ok,ok and vim.api.nvim_get_commands({builtin=false}).RustAttr or tostring(err)}
end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close()
vim.cmd('qa!')
