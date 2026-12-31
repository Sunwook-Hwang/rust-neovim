local f=require('ffi');f.cdef[[int reovim_spell_dictionary_fixture(const char *,const char *,uint64_t *);const char *reovim_spell_dictionary_last(void);int reovim_spell_dictionary_lifecycle(uint64_t *);]]
local lib=f.load(vim.env.REOVIM_SPELL_LIBRARY);_G.dictionary_library=lib;local count=f.new('uint64_t[1]');local conditions=0
local function run()
 for _,spec in ipairs({'','aeiou','aeiou/aa/aaa','aeiou/','ae/界/α','a/'..string.rep('x',29),'a/'..string.rep('x',30)})do
  for _,word in ipairs({'','a','ab','aaa','banana','a a','aa aaa','α界́','\255a'})do
   assert(lib.reovim_spell_dictionary_fixture(spec,word,count)==1,spec..':'..vim.inspect(word)..':'..f.string(lib.reovim_spell_dictionary_last()));conditions=conditions+1
  end
 end
 assert(lib.reovim_spell_dictionary_lifecycle(count)==1,f.string(lib.reovim_spell_dictionary_last()));conditions=conditions+1
end
jit.off(run,true);run();vim.fn.writefile({vim.json.encode({comparisons=tonumber(count[0]),conditions=conditions})},vim.env.REOVIM_REPORT);vim.cmd('qa!')
