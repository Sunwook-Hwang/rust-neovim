local rows={};local root=vim.env.REOVIM_SPELL_ROOT
vim.o.swapfile=false;vim.opt.runtimepath:prepend(root)
-- Affix and compound owners remain Native; these fixtures feed their actual lookup trees.
vim.fn.writefile({'SET UTF-8','PFXPOSTPONE','COMPOUNDMIN 1','COMPOUNDFLAG C','COMPOUNDWORDMAX 4','SYLLABLE aeiou/aa','COMPOUNDSYLMAX 3','RARE R','FORBIDDENWORD B','KEEPCASE K','NEEDAFFIX N','NEEDCOMPOUND Q','PFX P Y 1','PFX P 0 re .','SFX S Y 1','SFX S 0 s .'},root..'/tree.aff')
vim.fn.writefile({'14','hello/C','world/C','hello world','book/CPS','read/CP','rare/R','bad/B','CamelCase/K','XMLParser/K','only/QC','affix/NP','Straße/C','界/C','alpha/C'},root..'/tree.dic')
vim.cmd('mkspell! '..root..'/spell/tree '..root..'/tree')
vim.fn.writefile({'SET UTF-8','NOBREAK'},root..'/nobreak.aff');vim.fn.writefile({'4','hello','world','界','alpha'},root..'/nobreak.dic');vim.cmd('mkspell! '..root..'/spell/nobreak '..root..'/nobreak')
local inputs={'',' ','hello world','hello\t\tworld','helloworld','helllo world','rebook','rebooks','reread','books','rare','Rare','bad','Bad','CamelCase','camelCase','XMLParser','XMLparser','only','onlyworld','affix','reaffix','Straße','STRASSE','界alpha','helloxworld','0b1010','0xFF99','42nd','3GPP','hello. world','Hello. World','α界','áhello','\255a','\195a',string.rep('A',253)}
for _,casemap in ipairs({'internal,keepascii','internal','keepascii',''})do
 vim.o.casemap=casemap
 for _,language in ipairs({'tree','nobreak','tree,nobreak','fixture','en','en_us','en,tree'})do
  if language=='fixture' then vim.cmd('mkspell! '..root..'/spell/fixture '..root..'/words.txt') end
  vim.bo.spelllang=language;vim.wo.spell=true
  for _,camel in ipairs({false,true})do
   vim.bo.spelloptions=camel and 'camel' or ''
   for _,input in ipairs(inputs)do
    rows[#rows+1]={casemap,language,camel,input,vim.fn.spellbadword(input),vim.spell.check(input)}
    vim.api.nvim_buf_set_lines(0,0,-1,false,{input:gsub('\t',' '),'hello world'})
    vim.api.nvim_win_set_cursor(0,{1,0});vim.cmd('normal! ]s');rows[#rows+1]={vim.api.nvim_win_get_cursor(0),vim.fn.spellbadword()}
   end
  end
 end
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
