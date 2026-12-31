-- Every ASCII byte near a keyword, using live buffer and syntax iskeyword tables.
local records={}
for _,engine in ipairs({1,2})do
 for _,setting in ipairs({'buffer','syntax_ascii','syntax_letters','syntax_clear'})do
  vim.o.regexpengine=engine;vim.cmd('enew!');vim.bo.iskeyword='@,48-57,_'
  local lines={};for byte=1,127 do
   if byte~=10 then local b=string.char(byte);lines[#lines+1]=b..'alpha'..b..' beta' end
  end
  lines[#lines+1]='é alpha 한글🙂 beta';lines[#lines+1]='alpha'..string.char(255)..' beta'
  vim.api.nvim_buf_set_lines(0,0,-1,true,lines)
  vim.cmd('syntax clear');vim.cmd('syntax keyword RWord alpha beta é 한글')
  if setting=='syntax_ascii'then vim.cmd('syntax iskeyword 1-127')
  elseif setting=='syntax_letters'then vim.cmd('syntax iskeyword @,48-57,_,192-255')
  elseif setting=='syntax_clear'then vim.cmd('syntax iskeyword 1-127');vim.cmd('syntax iskeyword clear')end
  for _,phase in ipairs({'before','after_option','after_edit'})do
   if phase=='after_option'then vim.bo.iskeyword='48-57,_,97-122'
   elseif phase=='after_edit'then vim.api.nvim_buf_set_lines(0,0,1,true,{'alpha beta'})end
   local values={}
   for row,text in ipairs(vim.api.nvim_buf_get_lines(0,0,-1,true))do
    for col=1,#text+1 do values[#values+1]=vim.fn.synIDattr(vim.fn.synID(row,col,1),'name')end
   end
   records[#records+1]={engine,setting,phase,values}
  end
 end
end
vim.fn.writefile({vim.json.encode(records)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
