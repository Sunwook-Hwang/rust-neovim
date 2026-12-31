local f=require('ffi');f.cdef[[int reovim_spell_phonetic_fixture(const char *,int,int,const char *,uint64_t *);const char *reovim_spell_phonetic_last(void);]]
local lib=f.load(vim.env.REOVIM_SPELL_LIBRARY);_G.phonetic_fixture_library=lib;local count=f.new('uint64_t[1]');local conditions=0
local function run()
 for _,casemap in ipairs({'internal,keepascii','internal','keepascii',''})do
  vim.o.casemap=casemap
  for _,input in ipairs({'','a','ab','abc','abca','bcab','abab','b','c','aabc abc',' a\t\tb ','x a','ΑσΣ界','ábc','\255abc','\195a','\192\175a',string.rep('a',253),string.rep('界',80)})do
   for _,control in ipairs({'','-','--7','3','^','$','^$','^^','<','<3','2$','7^^'})do
    for mode=0,5 do for flags=0,7 do
     assert(lib.reovim_spell_phonetic_fixture(input,mode,flags,control,count)==1,casemap..':'..vim.inspect(input)..':'..control..':'..mode..':'..flags..':'..f.string(lib.reovim_spell_phonetic_last()));conditions=conditions+1
    end end
   end
  end
 end
end
jit.off(run,true);run();vim.fn.writefile({vim.json.encode({comparisons=tonumber(count[0]),conditions=conditions})},vim.env.REOVIM_REPORT);vim.cmd('qa!')
