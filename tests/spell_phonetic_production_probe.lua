local rows={};local root=vim.env.REOVIM_SPELL_ROOT
vim.o.swapfile=false;vim.opt.runtimepath:prepend(root)
-- Exercise two actual .aff/.dic formats, including non-ASCII SOFO mappings and SAL controls.
vim.fn.writefile({'SET UTF-8','SOFOFROM abcABCΣσ界','SOFOTO xxxYYYσσ界'},root..'/sofo.aff')
vim.fn.writefile({'6','abc','ABC','Σ','σ','界','ab界'},root..'/sofo.dic')
vim.cmd('mkspell! '..root..'/spell/sofo '..root..'/sofo')
vim.fn.writefile({'SET UTF-8','SAL followup true','SAL collapse_result true','SAL remove_accents true','SAL abc x','SAL ab y','SAL a z','SAL bc q','SAL b p','SAL c s','SAL σ σ','SAL 界 界'},root..'/sal.aff')
vim.fn.writefile({'8','abc','ab','a','bc','b','c','σ','界'},root..'/sal.dic')
vim.cmd('mkspell! '..root..'/spell/sal '..root..'/sal')
local function record(word)
 local ok,result=pcall(vim.fn.soundfold,word)
 rows[#rows+1]={vim.o.casemap,vim.bo.spelllang,vim.wo.spell,word,ok,result}
end
for _,casemap in ipairs({'internal,keepascii','internal','keepascii',''})do
 vim.o.casemap=casemap
 for _,language in ipairs({'sofo','sal','en','en_us','sofo,sal','sal,sofo',''})do
  vim.bo.spelllang=language
  for _,enabled in ipairs({false,true})do
   vim.wo.spell=enabled
   for _,word in ipairs({'','abc','ABC','Abc','abca','bcab','abcdef','hello world','helllo',' a\t\tb ','ΣσΣ','界界α','ábc','\255abc','\195a',string.rep('a',253),string.rep('界',80)})do record(word)end
  end
 end
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
