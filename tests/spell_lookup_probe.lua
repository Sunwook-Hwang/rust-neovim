local f=require('ffi');f.cdef[[int reovim_spell_lookup_fixture(char *,uint64_t *);const char *reovim_spell_lookup_last(void);int reovim_spell_lookup_corrupt(uint64_t *);]]
local lib=f.load(vim.env.REOVIM_SPELL_LIBRARY);_G.lookup_library=lib;local count=f.new('uint64_t[1]');local conditions=0;local root=vim.env.REOVIM_SPELL_ROOT
vim.o.swapfile=false;vim.opt.runtimepath:prepend(root);vim.cmd('mkspell! '..root..'/spell/fixture '..root..'/words.txt')
vim.fn.writefile({'SET UTF-8','PFXPOSTPONE','COMPOUNDMIN 1','COMPOUNDFLAG C','COMPOUNDWORDMAX 4','SYLLABLE aeiou/aa','COMPOUNDSYLMAX 3','RARE R','FORBIDDENWORD B','KEEPCASE K','NEEDAFFIX N','NEEDCOMPOUND Q','PFX P Y 1','PFX P 0 re .','SFX S Y 1','SFX S 0 s .'},root..'/tree.aff')
vim.fn.writefile({'14','hello/C','world/C','hello world','book/CPS','read/CP','rare/R','bad/B','CamelCase/K','XMLParser/K','only/QC','affix/NP','Straße/C','界/C','alpha/C'},root..'/tree.dic')
vim.cmd('mkspell! '..root..'/spell/tree '..root..'/tree')
vim.fn.writefile({'SET UTF-8','NOBREAK'},root..'/nobreak.aff');vim.fn.writefile({'4','hello','world','界','alpha'},root..'/nobreak.dic');vim.cmd('mkspell! '..root..'/spell/nobreak '..root..'/nobreak')
local inputs={'',' ','hello','helllo','hello world','hello\t\tworld','helloworld','rebook','rebooks','books','rare','bad','onlyworld','reaffix','42nd','0xFF99','0b1010','3GPP','CamelCase','camelCase','XMLParser','Straße','STRASSE','Σ','ΑΣΑ','界α word','العربية hello','áhello','hello🙂world','hello\'world','\255a','\195a',string.rep('A',253)}
local function run()
 for _,casemap in ipairs({'internal,keepascii','internal','keepascii',''})do
  vim.o.casemap=casemap
  for _,language in ipairs({'fixture','fixture,cjk','en','en_us','en,fixture','tree','nobreak','tree,nobreak'})do
   vim.bo.spelllang=language;vim.wo.spell=true
   for _,camel in ipairs({false,true})do
    vim.bo.spelloptions=camel and 'camel' or ''
    for _,input in ipairs(inputs)do
     local s=f.new('char[?]',#input+1,input)
     assert(lib.reovim_spell_lookup_fixture(s,count)==1,casemap..':'..language..':'..tostring(camel)..':'..vim.inspect(input)..':'..f.string(lib.reovim_spell_lookup_last()));conditions=conditions+1
    end
   end
  end
 end
 assert(lib.reovim_spell_lookup_corrupt(count)==1,f.string(lib.reovim_spell_lookup_last()));conditions=conditions+1
end
jit.off(run,true);run();vim.fn.writefile({vim.json.encode({comparisons=tonumber(count[0]),conditions=conditions})},vim.env.REOVIM_REPORT);vim.cmd('qa!')
