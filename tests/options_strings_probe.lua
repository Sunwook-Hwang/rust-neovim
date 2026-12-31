-- Function-level string option set/reset/completion contracts, no UI workload.
local rows={}
local function check(name,fn)
 local ok,value=pcall(fn);rows[#rows+1]={name,ok,ok and value or tostring(value):gsub('0x%x+','ADDRESS')}
end
local cases={
 {'bufhidden',{'','hide','wipe','delete','bad'}},
 {'cinoptions',{'','>4,e2,n-1','(0,W4','invalid'}},
 {'colorcolumn',{'','80','+1,-2','1,2,3','invalid'}},
 {'concealcursor',{'','nvic','nn','x'}},
 {'cpoptions',{'','aABceFs_','+','bad!'}},
 {'diffopt',{'','internal,filler','algorithm:histogram','invalid'}},
 {'formatoptions',{'','tcq','jcro','x'}},
 {'iconstring',{'','%f','%{','custom'}},
 {'mouse',{'','a','nv','x'}},
 {'rulerformat',{'','%l:%c','%{','%20(%l:%c%)'}},
 {'shortmess',{'','filnxtToOF','abCq','invalid'}},
 {'spellcapcheck',{'','[.?!]\\_s\\+','[','[A-Z]'}},
 {'statuscolumn',{'','%l','%{','%s%=%l'}},
 {'statusline',{'','%f','%{','%=%l:%c'}},
 {'tabline',{'','%f','%{','custom'}},
 {'titlestring',{'','%f','%{','custom'}},
 {'whichwrap',{'','b,s','h,l','x'}},
 {'winbar',{'','%f','%{','custom'}},
 {'filetype',{'','lua','foo.bar','bad/name','한글'}},
 {'syntax',{'','lua','foo.bar','bad/name','한글'}},
 {'keymap',{'','missing_keymap','bad/name','한글'}},
 {'fileformat',{'unix','dos','mac','invalid'}},
}
for _,case in ipairs(cases)do
 local name,values=case[1],case[2]
 check('set-'..name,function()
  local old=vim.api.nvim_get_option_value(name,{});local result={}
  for _,value in ipairs(values)do local ok,error=pcall(vim.api.nvim_set_option_value,name,value,{});result[#result+1]={ok,ok and '' or tostring(error),vim.api.nvim_get_option_value(name,{})}end
  vim.api.nvim_set_option_value(name,old,{});return result
 end)
 for _,prefix in ipairs({'','a','-','invalid'})do check('complete-'..name..'-'..prefix,function()return vim.fn.getcompletion('set '..name..'='..prefix,'cmdline')end)end
end
for _,name in ipairs({'encoding','eventignore','eventignorewin','winhighlight','listchars','fillchars'})do
 for _,prefix in ipairs({'','a','B','-','invalid'})do check('complete-'..name..'-'..prefix,function()return vim.fn.getcompletion('set '..name..'='..prefix,'cmdline')end)end
end
local file=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
