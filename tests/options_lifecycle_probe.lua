-- Production option functions, scoped state and diagnostics; no UI/E2E workload.
local rows={}
local function check(name,fn)
 local ok,value=pcall(fn);rows[#rows+1]={name,ok,ok and value or tostring(value):gsub('0x%x+','ADDRESS')}
end
check('all-info',function()return vim.api.nvim_get_all_options_info()end)
for _,name in ipairs({'langremap','langnoremap','hlsearch','modifiable','lisp','foldlevel','foldminlines','showtabline','title','icon','endofline','fixendofline','bomb','autochdir','iminsert','imsearch','sidescrolloff','virtualedit','backupcopy','winblend'})do
 check('option-'..name,function()
  local old=vim.api.nvim_get_option_value(name,{})
  local values=type(old)=='boolean' and {false,true,false} or type(old)=='number' and {0,1,2} or name=='virtualedit' and {'','all','none','none,all'} or {'','auto','yes','no'}
  local result={}
  for _,value in ipairs(values)do
   local ok,err=pcall(vim.api.nvim_set_option_value,name,value,{})
   result[#result+1]={ok,ok and '' or tostring(err),vim.api.nvim_get_option_value(name,{})}
  end
  vim.api.nvim_set_option_value(name,old,{})
  return result
 end)
 check('reset-'..name,function()vim.cmd('set '..name..'&');return {vim.api.nvim_get_option_value(name,{}),vim.api.nvim_get_option_info2(name,{})}end)
end
for _,scope in ipairs({'global','local'})do
 for _,name in ipairs({'tabstop','shiftwidth','scrolloff','sidescrolloff','virtualedit','backupcopy','fileformat','formatoptions'})do
  check(scope..'-'..name,function()return {vim.api.nvim_get_option_value(name,{scope=scope}),vim.api.nvim_get_option_info2(name,{scope=scope})}end)
 end
end
local file=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
