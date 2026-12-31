local root=assert(vim.env.REOVIM_SPELL_ROOT);local rows={}
vim.o.swapfile=false;vim.o.hidden=true;vim.opt.runtimepath:prepend(root)
vim.cmd('autocmd! SpellFileMissing')
vim.cmd('mkspell! '..root..'/spell/fixture '..root..'/words.txt')
local function record(tag,action)
 local ok,err=pcall(action)
 rows[#rows+1]={tag,ok,ok and '' or tostring(err),vim.bo.spelllang,vim.bo.spellfile,vim.wo.spell,vim.fn.spellbadword('hello helllo'),vim.spell.check('hello helllo'),#vim.api.nvim_list_wins()}
end
for _,lang in ipairs({'fixture','fixture,cjk','cjk,fixture','fixture,fixture','en_us','en_gb','en_us,en_gb','en_us,en_zz','en,fixture',root..'/spell/fixture.utf-8.spl',root..'/spell/fixture_us.utf-8.spl'})do
 record('language '..lang,function()vim.wo.spell=true;vim.bo.spelllang=lang end)
end
for _,cap in ipairs({'','[.!?]\\_[\\])\'" \t]\\+','a*','\\('})do record('cap '..cap,function()vim.bo.spellcapcheck=cap end)end
vim.bo.spellcapcheck='[.!?]\\_[\\])\'" \t]\\+';vim.bo.spelllang='fixture'
vim.fn.writefile({'/encoding=utf-8','extra'},root..'/extra.add');vim.cmd('mkspell! '..root..'/extra.add.spl '..root..'/extra.add')
for _,file in ipairs({root..'/extra.add',root..'/extra.add,'..root..'/extra.add',''})do record('file '..file,function()vim.bo.spellfile=file end)end
for _,mode in ipairs(vim.env.REOVIM_SPELL_SCENARIO and {vim.env.REOVIM_SPELL_SCENARIO} or {})do
 vim.cmd('only!');vim.cmd('enew');vim.wo.spell=false;vim.bo.spelllang='fixture';vim.bo.spellfile='';vim.cmd('vsplit');vim.wo.spell=true
 if mode=='recover' then vim.fn.delete(root..'/spell/recover.utf-8.spl') end
 local target=vim.api.nvim_get_current_buf();local targetwin=vim.api.nvim_get_current_win();local calls=0;local effects={}
 local id=vim.api.nvim_create_autocmd('SpellFileMissing',{callback=function(args)
  calls=calls+1;effects[#effects+1]=args.match
  if mode=='recover' then assert(vim.fn.writefile(vim.fn.readfile(root..'/spell/fixture.utf-8.spl','b'),root..'/spell/recover.utf-8.spl','b')==0)
  elseif mode=='mutate' then vim.bo.spelllang='en';vim.wo.spell=true
  elseif mode=='switch' then vim.cmd('enew');vim.bo.spelllang='en';vim.wo.spell=true
  elseif mode=='close' then vim.api.nvim_win_close(targetwin,true)
  elseif mode=='wipe' then local ok,err=pcall(vim.api.nvim_buf_delete,target,{force=true});effects[#effects+1]={ok,ok and '' or tostring(err)} end
 end})
 record('missing '..mode,function()vim.bo.spelllang=mode end)
 rows[#rows+1]={mode,calls,effects,vim.api.nvim_buf_is_valid(target),vim.api.nvim_win_is_valid(targetwin)}
 vim.api.nvim_del_autocmd(id)
 vim.wo.spell=false
end
-- Buffer-local option changes visit the first spelling window in the current tab.
if not vim.env.REOVIM_SPELL_SCENARIO then
vim.cmd('only!');vim.cmd('enew');vim.bo.spelllang='fixture';vim.wo.spell=false;vim.cmd('vsplit');vim.wo.spell=true
record('shared window option',function()vim.bo.spelllang='cjk,fixture' end)
vim.cmd('tabnew');vim.bo.spelllang='en';vim.wo.spell=true;record('other tab',function()vim.bo.spelllang='en_gb' end)
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT));vim.cmd('qa!')
