-- Direct Native startup functions with controlled option state; no UI workload.
local ffi=require('ffi')
ffi.cdef('void set_init_2(bool); void set_init_3(void); void reset_option_was_set(int); int find_option(const char *);')
local rows={}
local initial={}
for _,name in ipairs({'autocomplete','autoread','fsync','undolevels','ttyfast','termbidi','fileencoding','helplang','runtimepath','packpath','backupdir','directory','undodir','viewdir'})do
 local info=vim.api.nvim_get_option_info2(name,{})
 initial[#initial+1]={name,vim.api.nvim_get_option_value(name,{}),info.default}
end
rows[#rows+1]={'startup',initial}
local function reset(name)ffi.C.reset_option_was_set(ffi.C.find_option(name))end
local function state(label)
 local values={}
 for _,name in ipairs({'scroll','window','shell','shellpipe','shellredir','fileformat','fileformats','title','icon'})do
  local info=vim.api.nvim_get_option_info2(name,{})
  values[#values+1]={name,vim.api.nvim_get_option_value(name,{}),info.default,info.was_set,info.last_set_sid,info.last_set_linenr}
 end
 rows[#rows+1]={label,values}
end
for _,set in ipairs({false,true})do
 for _,rows_count in ipairs({17,25,43})do
  vim.o.lines=rows_count;vim.o.scroll=3;vim.o.window=7
  if not set then reset('scroll');reset('window')end
  ffi.C.set_init_2(true);state('second-'..tostring(set)..'-'..rows_count)
 end
end
for _,shell in ipairs({'csh','tcsh','sh','ksh','mksh','pdksh','zsh','zsh-beta','bash','fish','ash','dash','unknown','/bin/bash -l','"/path with spaces/tcsh" -f',''})do
 for mask=0,3 do
  for _,empty in ipairs({false,true})do
   vim.api.nvim_buf_set_lines(0,0,-1,false,empty and {''}or{'nonempty'})
   vim.o.shell=shell;vim.o.shellpipe='custom-pipe';vim.o.shellredir='custom-redir'
   if mask%2==0 then reset('shellpipe')end
   if mask<2 then reset('shellredir')end
   vim.o.fileformats='mac,dos,unix';vim.o.fileformat='unix'
   if mask==0 then reset('fileformats')end
   vim.o.title=true;vim.o.icon=true
   if mask==0 then reset('title');reset('icon')end
   ffi.C.set_init_3();state('third-'..shell..'-'..mask..'-'..tostring(empty))
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
