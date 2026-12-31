local f=require('ffi');f.cdef[[int reovim_spell_navigation_fixture(uint64_t *);const char *reovim_spell_navigation_last(void);]]
local lib=f.load(vim.env.REOVIM_SPELL_LIBRARY);_G.navigation_library=lib
local count=f.new('uint64_t[1]');local conditions=0;local root=vim.env.REOVIM_SPELL_ROOT
vim.o.swapfile=false;vim.opt.runtimepath:prepend(root);vim.cmd('mkspell! '..root..'/spell/fixture '..root..'/words.txt')
vim.o.shortmess=vim.o.shortmess..'s'
local lines={'hello helllo world','Hello. world','', ' \t hello world','界α helllo áhello','hello', 'world helllo','CamelCase XMLparser','Straße STRASSE','\255a \195a helllo'}
local function run()
 for _,language in ipairs({'fixture','en','en_us'})do
  vim.bo.spelllang=language
  for _,gate in ipairs({'plain','syntax','noplainbuffer'})do
   vim.cmd('syntax clear');vim.bo.spelloptions=gate=='noplainbuffer' and 'noplainbuffer' or ''
   if gate=='syntax' then vim.cmd('syntax match NavigationNoSpell /helllo/ contains=@NoSpell')end
   for _,wrap in ipairs({true,false})do
    vim.o.wrapscan=wrap;vim.wo.spell=true;vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
    for n=1,#lines do
     vim.api.nvim_win_set_cursor(0,{n,0});assert(lib.reovim_spell_navigation_fixture(count)==1,language..':'..gate..':'..n..':'..f.string(lib.reovim_spell_navigation_last()));conditions=conditions+1
    end
   end
  end
 end
 vim.wo.spell=false;vim.api.nvim_win_set_cursor(0,{1,0});assert(lib.reovim_spell_navigation_fixture(count)==1,f.string(lib.reovim_spell_navigation_last()));conditions=conditions+1
end
jit.off(run,true);run();vim.fn.writefile({vim.json.encode({comparisons=tonumber(count[0]),conditions=conditions})},vim.env.REOVIM_REPORT);vim.cmd('qa!')
