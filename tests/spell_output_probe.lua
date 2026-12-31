local f=require('ffi');f.cdef[[int reovim_spell_output_fixture(char *,char *,int,int,int,int,uint64_t *);const char *reovim_spell_output_last(void);void reovim_spell_output_dispatch(int,int,int);void reovim_spell_output_replacement(const char *,const char *);void reovim_spell_output_count(const char *,int);int reovim_spell_output_incoming(uint64_t *);]]
local lib=f.load(vim.env.REOVIM_SPELL_LIBRARY);_G.spell_output_library=lib;_G.output_dispatch=function(r,k,force)lib.reovim_spell_output_dispatch(r,k,force)end
local root=vim.env.REOVIM_SPELL_ROOT;local count=f.new('uint64_t[1]');local conditions=0;local observations={}
vim.o.swapfile=false;vim.opt.runtimepath:prepend(root);vim.cmd('mkspell! '..root..'/spell/fixture '..root..'/words.txt')
vim.fn.writefile({'SET UTF-8','PFXPOSTPONE','RARE R','FORBIDDENWORD B','KEEPCASE K','NEEDCOMPOUND Q','PFX P Y 1','PFX P 0 re .'},root..'/tree.aff');vim.fn.writefile({'8','book/P','read/P','hello','world','rare/R','bad/B','CamelCase/K','only/Q'},root..'/tree.dic');vim.cmd('mkspell! '..root..'/spell/tree '..root..'/tree')
vim.fn.writefile({'/encoding=utf-8','/regions=usgb','hello/1','world/2','hello world/12','CamelCase/='},root..'/regions.txt');vim.cmd('mkspell! '..root..'/spell/regions '..root..'/regions.txt')
vim.fn.writefile({'/encoding=utf-8','/regions=usfr','hello/1','world/2'},root..'/regions2.txt');vim.cmd('mkspell! '..root..'/spell/regions2 '..root..'/regions2.txt')
local function fixture(word,pattern,flags,bits,kind,stop)
 local w=f.new('char[?]',#word+1,word);local p=pattern and f.new('char[?]',#pattern+1,pattern)or nil
 assert(lib.reovim_spell_output_fixture(w,p,flags,bits,kind,stop or 0,count)==1,vim.inspect({word,pattern,flags,bits,kind})..f.string(lib.reovim_spell_output_last()));conditions=conditions+1
end
local function run()
 assert(lib.reovim_spell_output_incoming(count)==1,f.string(lib.reovim_spell_output_last()));conditions=conditions+1
 for _,language in ipairs({'fixture','tree','regions_us','regions,regions2'})do
  vim.bo.spelllang=language;vim.wo.spell=true;lib.reovim_spell_output_count('hello',12)
  for _,word in ipairs({'hello','CamelCase','HELLO','Straße','Σ','áhello','\255a','\195a'})do
   for flags=0,31 do
    for _,bits in ipairs({0,2,4,0x40,0x80,8,0x10,0x10001,0x7f0001,0x01000000})do fixture(word,nil,flags,bits,0)end
    for _,pat in ipairs({'','he','HE','Stra','\255'})do fixture(word,pat,flags,0,0)end
   end
  end
  for _,pattern in ipairs({'bo','re','RE','Ca','Stra',''})do
   for flags=0,31,3 do fixture('book',pattern,flags,0x01000000,1);for stop=0,3 do fixture('',pattern,flags,0,2,stop)end end
  end
  for _,w in ipairs({'straße','Σ','σ','界α','áhello','\255a','\195a',string.rep('a',253)})do fixture(w,nil,0,0x01000000,1);fixture(w,'re',4,0x01000000,1)end
  fixture('',nil,0,0,2);fixture('',nil,2,0,2)
 end
 -- Full Ex parents use actual canonical command/message/option owners.
 vim.bo.spelllang='tree';vim.wo.spell=true
 for kind=1,2 do for force=0,1 do
  local results={}
  for rust=0,1 do
   local source=vim.api.nvim_get_current_buf();local windows=#vim.api.nvim_list_wins()
   local output=vim.api.nvim_exec2('lua _G.output_dispatch('..rust..','..kind..','..force..')',{output=true}).output
   results[rust+1]={output,vim.bo.spelllang,vim.wo.spell,vim.api.nvim_buf_get_lines(0,0,-1,false),#vim.api.nvim_list_wins()-windows}
   if kind==2 then vim.cmd('close!');assert(vim.api.nvim_get_current_buf()==source)end
  end
  assert(vim.deep_equal(results[1],results[2]),vim.inspect({kind,force,results}));observations[#observations+1]=results[1];conditions=conditions+1;count[0]=count[0]+1
 end end
 for _,pair in ipairs({{'helllo','hello'},{'etc','etc.'},{'word',''},{'longword','x'},{'x','longword'},{'a.b','A.B'},{'absent','present'},{false,false}})do
  local results={}
  for rust=0,1 do
   vim.cmd('enew!');vim.api.nvim_buf_set_lines(0,0,-1,false,{'helllo helllo world','etc etc. etc','word longword x a.b','helllo'});vim.api.nvim_win_set_cursor(0,{2,1});vim.o.wrapscan=true
   lib.reovim_spell_output_replacement(pair[1]or nil,pair[2]or nil);vim.v.errmsg=''
   local ok,reply=pcall(vim.api.nvim_exec2,'lua _G.output_dispatch('..rust..',0,0)',{output=true});local output=ok and reply.output or tostring(reply)
   local after=vim.api.nvim_buf_get_lines(0,0,-1,false);local cursor=vim.api.nvim_win_get_cursor(0);local err=vim.v.errmsg
   local undo=pcall(vim.cmd,'undo');local reverted=vim.api.nvim_buf_get_lines(0,0,-1,false);local redo=pcall(vim.cmd,'redo')
   results[rust+1]={output,after,cursor,err,vim.o.wrapscan,undo,reverted,redo,vim.api.nvim_buf_get_lines(0,0,-1,false)}
  end
  assert(vim.deep_equal(results[1],results[2]),vim.inspect({pair,results}));observations[#observations+1]=results[1];conditions=conditions+1;count[0]=count[0]+1
 end
end
jit.off(run,true);run();vim.fn.writefile({vim.json.encode({comparisons=tonumber(count[0]),conditions=conditions,ex_observations=observations})},vim.env.REOVIM_REPORT);vim.cmd('qa!')
