-- Actual digraph reader and clipboard provider call boundaries; no key loop.
local ffi=require('ffi')
ffi.cdef[[int get_digraph(bool);int ins_typebuf(char *,int,int,bool,bool);void flush_buffers(int);extern int State,no_mapping,allow_keys;]]
local records={}
local function put(s)
 local b=ffi.new('char[?]',#s+1,s);assert(ffi.C.ins_typebuf(b,-1,0,false,false)~=0)
end
for _,pair in ipairs({'AE','a:','Co','ZZ','\027','A\027','🙂A'})do
 ffi.C.flush_buffers(1);ffi.C.State=1;put(pair)
 records[#records+1]={'digraph',pair,ffi.C.get_digraph(false),tonumber(ffi.C.no_mapping),tonumber(ffi.C.allow_keys)}
end
local calls={};local contents={['*']={{'star','🙂'},'V'},['+']={{'plus'},'v'}}
vim.g.clipboard={name='direct-boundary',copy={['*']=function(lines,kind)calls[#calls+1]={'copy','*',vim.deepcopy(lines),kind};contents['*']={vim.deepcopy(lines),kind}end,['+']=function(lines,kind)calls[#calls+1]={'copy','+',vim.deepcopy(lines),kind};contents['+']={vim.deepcopy(lines),kind}end},paste={['*']=function()calls[#calls+1]={'paste','*'};return contents['*']end,['+']=function()calls[#calls+1]={'paste','+'};return contents['+']end},cache_enabled=0}
vim.cmd('runtime autoload/provider/clipboard.vim')
for _,mode in ipairs({'','unnamed','unnamedplus','unnamed,unnamedplus'})do
 vim.o.clipboard=mode
 for _,reg in ipairs({'*','+','"'})do
  vim.fn.setreg(reg,{'written','界'},'V')
  records[#records+1]={'clipboard',mode,reg,vim.fn.getreg(reg,1,true),vim.fn.getregtype(reg),vim.deepcopy(calls)}
 end
end
ffi.C.flush_buffers(1);io.write(vim.json.encode(records),'\n')
