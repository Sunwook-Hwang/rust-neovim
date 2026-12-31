local f=require('ffi')
f.cdef[[int reovim_spell_character_fixture(const char *,int,int,int,uint64_t *);const char *reovim_spell_character_last(void);]]
local lib=f.load(vim.env.REOVIM_SPELL_LIBRARY);_G.spell_character_fixture_library=lib
local count=f.new('uint64_t[1]');local conditions=0
local inputs={'',' ','abc','Abc','ABC','ABc','aBC','a1B','XMLParser','helloWorld','a\'b','a-b','Σ','ΑΣ','ΑΣΑ','ςα','Straße','界α·word','áB','العربية','🙂word','\255a','\195a','x.add','a.add,b.add','bad.txt','a\\,b.add','  *#/\tword',string.rep('A',260)}
local function run()
 for _,casemap in ipairs({'internal,keepascii','internal','keepascii',''})do
  vim.o.casemap=casemap
  for _,input in ipairs(inputs)do
   for cjk=0,1 do for mid=0,1 do for policy=0,1 do
    assert(lib.reovim_spell_character_fixture(input,cjk,mid,policy,count)==1,casemap..':'..vim.inspect(input)..':'..cjk..':'..mid..':'..policy..':'..f.string(lib.reovim_spell_character_last()))
    conditions=conditions+1
   end end end
  end
 end
end
jit.off(run,true);run()
vim.fn.writefile({vim.json.encode({comparisons=tonumber(count[0]),conditions=conditions})},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
