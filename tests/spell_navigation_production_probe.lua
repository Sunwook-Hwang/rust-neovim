local root=vim.env.REOVIM_SPELL_ROOT;local rows={};vim.o.swapfile=false;vim.o.shortmess=vim.o.shortmess..'s';vim.opt.runtimepath:prepend(root)
vim.cmd('mkspell! '..root..'/spell/fixture '..root..'/words.txt')
vim.fn.writefile({'SET UTF-8','RARE R','FORBIDDENWORD B','KEEPCASE K'},root..'/nav.aff');vim.fn.writefile({'7','hello','world','hello world','rare/R','bad/B','CamelCase/K','Straße'},root..'/nav.dic');vim.cmd('mkspell! '..root..'/spell/nav '..root..'/nav')
local lines={'hello helllo world','Hello. world','', '\t hello world','hello','world helllo','rare bad CamelCase','Straße STRASSE','界α áhello','\255a \195a helllo'}
local ns=vim.api.nvim_create_namespace('navigation');local events={}
for _,lang in ipairs({'fixture','nav','en_us'})do
 vim.bo.spelllang=lang;vim.wo.spell=true
 for _,gate in ipairs({'plain','syntax','noplainbuffer','persistent','provider-true','provider-false'})do
  vim.cmd('syntax clear');vim.bo.spelloptions=gate=='noplainbuffer' and 'noplainbuffer' or '';vim.api.nvim_buf_clear_namespace(0,ns,0,-1);vim.api.nvim_set_decoration_provider(ns,{})
  if gate=='syntax' then vim.cmd('syntax match NavigationNoSpell /helllo/ contains=@NoSpell')end
  vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
  if gate=='persistent' then vim.api.nvim_buf_set_extmark(0,ns,0,6,{end_col=12,spell=false})end
  if gate:find('provider',1,true) then vim.api.nvim_set_decoration_provider(ns,{_on_spell_nav=function(_,win,buf,srow,scol,erow,ecol)
   events[#events+1]={srow,scol,erow,ecol}
   vim.api.nvim_buf_set_extmark(buf,ns,srow,0,{end_col=#lines[srow+1],spell=gate=='provider-true',ephemeral=true})
  end})end
  for _,wrap in ipairs({true,false})do
   vim.o.wrapscan=wrap
   for _,position in ipairs({{1,0},{1,7},{2,0},{3,0},{5,2},{7,0},{8,0},{10,0}})do
    for _,command in ipairs({']s','[s',']S','[S',']r','[r'})do
     events={};vim.api.nvim_win_set_cursor(0,position);local ok,err=pcall(vim.cmd,'normal! '..command)
     rows[#rows+1]={lang,gate,wrap,position,command,ok,ok and '' or tostring(err),vim.api.nvim_win_get_cursor(0),vim.fn.spellbadword(),events}
    end
   end
  end
 end
end
vim.api.nvim_set_decoration_provider(ns,{});vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
