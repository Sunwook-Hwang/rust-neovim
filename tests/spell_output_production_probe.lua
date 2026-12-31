local root=vim.env.REOVIM_SPELL_ROOT;local rows={};local f=require('ffi')
f.cdef[[extern char *repl_from;extern char *repl_to;char *xstrdup(const char *);void xfree(void *);typedef struct SlangHeader {struct SlangHeader *next;char *name;} SlangHeader;extern SlangHeader *first_lang;void count_common_word(void *,char *,int,uint8_t);]]
vim.o.swapfile=false;vim.o.hidden=true;vim.opt.runtimepath:prepend(root);vim.cmd('mkspell! '..root..'/spell/fixture '..root..'/words.txt')
vim.fn.writefile({'SET UTF-8','PFXPOSTPONE','RARE R','FORBIDDENWORD B','KEEPCASE K','NEEDCOMPOUND Q','PFX P Y 1','PFX P 0 re .'},root..'/tree.aff');vim.fn.writefile({'8','book/P','read/P','hello','world','rare/R','bad/B','CamelCase/K','only/Q'},root..'/tree.dic');vim.cmd('mkspell! '..root..'/spell/tree '..root..'/tree')
for _,item in ipairs({{'regions','usgb'},{'regions2','usfr'}})do vim.fn.writefile({'/encoding=utf-8','/regions='..item[2],'hello/1','world/2','hello world/12','CamelCase/='},root..'/'..item[1]..'.txt');vim.cmd('mkspell! '..root..'/spell/'..item[1]..' '..root..'/'..item[1]..'.txt')end
for _,language in ipairs({'fixture','tree','regions_us','regions_gb','regions,regions2','fixture,tree','en_us,en_gb'})do
 vim.bo.spelllang=language;vim.wo.spell=true
 if language=='fixture' then local p=f.C.first_lang;while p~=nil do if f.string(p.name)=='fixture' then for i=1,260 do f.C.count_common_word(p,f.cast('char *','hello'),-1,255)end;break end;p=p.next end end
 local ok,result=pcall(vim.api.nvim_exec2,'spellinfo',{output=true});rows[#rows+1]={language,'info',ok,ok and result.output or tostring(result)}
 if not language:find('en_',1,true)then for _,force in ipairs({'','!'})do
  local source=vim.api.nvim_get_current_buf();local windows=#vim.api.nvim_list_wins();local ok,result=pcall(vim.api.nvim_exec2,'spelldump'..force,{output=true});rows[#rows+1]={language,'dump'..force,ok,ok and result.output or tostring(result),vim.bo.spelllang,vim.wo.spell,vim.api.nvim_buf_get_lines(0,0,-1,false),#vim.api.nvim_list_wins()-windows};if vim.api.nvim_get_current_buf()~=source then vim.cmd('close!')end
 end end
end
vim.bo.spelllang='tree';vim.wo.spell=true
local id=vim.api.nvim_create_autocmd('BufEnter',{callback=function(args)if vim.api.nvim_buf_get_name(args.buf)=='' then vim.api.nvim_buf_set_lines(args.buf,0,-1,false,{'autocommand content'})end end})
local ok,out=pcall(vim.api.nvim_exec2,'spelldump!',{output=true});rows[#rows+1]={'new-buffer callback',ok,ok and out.output or tostring(out),vim.api.nvim_buf_get_lines(0,0,-1,false)};vim.api.nvim_del_autocmd(id);vim.cmd('close!')
local ns=vim.api.nvim_create_namespace('spell-replacement')
for _,pair in ipairs({{'helllo','hello'},{'etc','etc.'},{'word',''},{'longword','x'},{'x','longword'},{'a.b','A.B'},{'Straße','Straßen'},{'absent','present'},{false,false}})do
 for _,ignore in ipairs({false,true})do
  vim.cmd('enew!');vim.api.nvim_buf_set_lines(0,0,-1,false,{'helllo helllo world','etc etc. etc','word longword x a.b','helllo Straße straße'});vim.api.nvim_win_set_cursor(0,{2,1});vim.o.wrapscan=true;vim.o.ignorecase=ignore
  vim.api.nvim_buf_set_extmark(0,ns,0,7,{end_col=13});vim.api.nvim_buf_set_extmark(0,ns,2,5,{end_col=12});f.C.xfree(f.C.repl_from);f.C.xfree(f.C.repl_to);f.C.repl_from=pair[1]and f.C.xstrdup(pair[1])or nil;f.C.repl_to=pair[2]and f.C.xstrdup(pair[2])or nil;vim.v.errmsg=''
  local ok,result=pcall(vim.api.nvim_exec2,'spellrepall',{output=true});local after=vim.api.nvim_buf_get_lines(0,0,-1,false);local cursor=vim.api.nvim_win_get_cursor(0);local error=vim.v.errmsg;local marks=vim.api.nvim_buf_get_extmarks(0,ns,0,-1,{details=true})
  local undo=pcall(vim.cmd,'undo');local reverted=vim.api.nvim_buf_get_lines(0,0,-1,false);local redo=pcall(vim.cmd,'redo')
  rows[#rows+1]={pair,ignore,ok,ok and result.output or tostring(result),after,cursor,error,vim.o.wrapscan,marks,undo,reverted,redo,vim.api.nvim_buf_get_lines(0,0,-1,false)}
 end
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
