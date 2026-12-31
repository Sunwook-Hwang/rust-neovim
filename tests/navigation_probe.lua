-- Exercise migrated input, positions, indentation and recursive include traversal.
local report={}
local function record(label,fn)
 local ok,value=pcall(fn)
 local text=type(value)=='table' and vim.json.encode(value) or tostring(value)
 -- Include messages may contain the isolated run directory.
 text=text:gsub(vim.pesc(vim.fn.getcwd()),'<cwd>')
 report[#report+1]={label,ok,(text:gsub('.',function(c)return ('%02x'):format(c:byte())end))}
end
local function fresh(lines)
 vim.cmd('enew!')
 vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
 vim.api.nvim_win_set_cursor(0,{1,0})
end
for _,key in ipairs({'<C-A>','<S-Tab>','<M-x>','<F12>','<LeftMouse>','<C-S-Left>',
 '<Leader>','<LocalLeader>','<lt>','<Char-233>','<Char-0x1f642>','<BS>','<Esc>',
 '<Up>','<S-F4>','<C-@>','<Nul>','<C-?>','<M-한>','abc','<Unknown>'}) do
 for _,special in ipairs({false,true}) do
  record('key '..key..' '..tostring(special),function()
   local decoded=vim.api.nvim_replace_termcodes(key,true,true,special)
   return {vim.fn.keytrans(decoded),vim.fn.str2list(decoded)}
  end)
 end
end
for _,expand in ipairs({false,true}) do
 for _,width in ipairs({2,4,8}) do
  for _,vts in ipairs({'','2,3,5'}) do
   fresh({'\talpha','    βeta','  \t中🙂x','', '{','  a;', '}','/* c */'})
   vim.bo.expandtab=expand;vim.bo.tabstop=width;vim.bo.shiftwidth=width
   vim.bo.vartabstop=vts
   record('indent '..tostring(expand)..width..vts,function()
    vim.cmd('normal! gg4>>2<<')
    return {vim.api.nvim_buf_get_lines(0,0,-1,false),vim.fn.indent(1),vim.fn.indent(2),vim.fn.getcurpos()}
   end)
  end
 end
end
for _,motion in ipairs({'w','e','b','f(','t)','%','j','gj','0','$','g0','g$','g_','|','3|','G','gg'}) do
 fresh({'á β (word) 🙂','\t中 x','next word',''})
 vim.api.nvim_win_set_cursor(0,{1,0})
 record('motion '..motion,function()vim.cmd('normal! '..motion);return vim.fn.getcurpos()end)
end
fresh({'first','second','third','fourth'})
for _,mark in ipairs({'a','b','A','B'}) do
 record('setmark '..mark,function()return {vim.fn.setpos("'"..mark,{0,2,1,0}),vim.fn.getpos("'"..mark)}end)
end
record('marks before',function()return vim.fn.getmarklist(vim.api.nvim_get_current_buf())end)
vim.cmd('2delete')
record('marks delete',function()return {vim.fn.getpos("'a"),vim.fn.getpos("'b"),vim.fn.getmarklist(vim.api.nvim_get_current_buf())}end)
vim.cmd('undo')
record('marks undo',function()return {vim.fn.getpos("'a"),vim.fn.getmarklist(vim.api.nvim_get_current_buf())}end)
for _,engine in ipairs({0,1,2}) do
 fresh({'alpha (βeta)','  alpha alpha','end α',''})
 vim.o.regexpengine=engine
 for _,pattern in ipairs({'alpha',[[\<alpha\>]],[[alpha\zs]],[[alpha\_s*alpha]],[[\(alpha\)\@<= ]],[[\%2lalpha]]}) do
  vim.api.nvim_win_set_cursor(0,{1,0})
  record('search '..engine..pattern,function()
   return {vim.fn.search(pattern,'W'),vim.fn.getcurpos(),vim.fn.searchcount({recompute=1,maxcount=100})}
  end)
 end
end
vim.fn.writefile({'#include "b.h"','#define TARGET 42','int target;'},'a.h')
vim.fn.writefile({'#include "a.h"','#define TARGET_B 43','int target_b;'},'b.h')
vim.fn.writefile({'#include "a.h"','#include "b.h"','#include "missing.h"','int target_main;'},'main.c')
for _,engine in ipairs({0,1,2}) do
 for _,inc in ipairs({[[^\s*#\s*include\s*]],[[^\s*#\s*include\s*"\zs[^" ]*\ze"]]}) do
  vim.cmd('edit! main.c');vim.o.regexpengine=engine
  vim.bo.path='.';vim.bo.include=inc;vim.bo.define=[[^\s*#\s*define]]
  for _,command in ipairs({'checkpath','checkpath!','ilist /target/','dlist /TARGET/','1isearch /target/','1dsearch /TARGET/','silent ijump /target/'}) do
   record('include '..engine..inc..command,function()return vim.fn.execute(command)end)
  end
 end
end
for _,expr in ipairs({'{}', "{'char':'x','forward':1,'until':0}", "{'char':'한','forward':0,'until':1}", "{'char':'á'}", "{'char':123}", "{'char':[]}", "{'forward':'0','until':'1'}", "{'forward':[], 'until':{}}", "v:null", "v:null_dict", "[]"}) do
 record('charsearch '..expr,function()
  local value=vim.fn.eval(expr)
  local ok,err=pcall(vim.fn.setcharsearch,value)
  return {ok,ok and '' or tostring(err),vim.fn.getcharsearch()}
 end)
end
local f=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));f:write(vim.json.encode(report));f:close()
vim.cmd('qa!')
