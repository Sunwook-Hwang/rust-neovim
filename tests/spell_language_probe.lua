local f=require('ffi')
f.cdef[[int reovim_spell_language_fixture(int,uint64_t *);const char *reovim_spell_language_last(void);]]
local lib=f.load(assert(vim.env.REOVIM_SPELL_LIBRARY));_G.language_fixture_library=lib
jit.off(true,true)
local comparisons,conditions=0,0
for _,lang in ipairs({'en','en_us','en_gb','en_us,en_gb','cjk,en','en,cjk','en,en'}) do
 vim.wo.spell=true;vim.bo.spelllang=lang
 for _,case in ipairs({0,1,2,79,80,81,200,254})do
  local count=f.new('uint64_t[1]');assert(lib.reovim_spell_language_fixture(case,count)==1,lang..' '..case..' '..f.string(lib.reovim_spell_language_last()));comparisons=comparisons+tonumber(count[0]);conditions=conditions+1
 end
end
vim.fn.writefile({vim.json.encode({comparisons=comparisons,conditions=conditions})},assert(vim.env.REOVIM_REPORT));vim.cmd('qa!')
