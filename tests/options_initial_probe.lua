-- Default/live option values only; no interactive editor workload.
local rows={}
for _,name in ipairs({'shell','shellpipe','shellredir','backupskip','cdpath','helplang','encoding','fileencodings','fileencoding','fileformats','fileformat','runtimepath','packpath','backupdir','directory','undodir','viewdir'})do
 local info=vim.api.nvim_get_option_info2(name,{})
 rows[#rows+1]={name,vim.api.nvim_get_option_value(name,{}),info.default}
end
local file=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
