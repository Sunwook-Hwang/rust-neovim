-- Digraph and keymap function consumers on initialized production state.
jit.off()
local rows={}
local function record(name,fn)
 local ok,result=pcall(fn);rows[#rows+1]={name,ok,ok and result or tostring(result)}
end
for _,pair in ipairs({{'xy','🙂'},{'xz','é'},{'xq','\204\129'},{'xp','A'},{'ab','x'},{'abc','x'},{'ab','xx'},{1,'x'},{'ab',1}})do
 record('set '..vim.inspect(pair),function()return vim.fn.digraph_set(unpack(pair))end)
end
for _,arg in ipairs({'xy','xz','xq','ab','abc',1,{}})do
 record('get '..vim.inspect(arg),function()return vim.fn.digraph_get(arg)end)
end
for _,arg in ipairs({true,false,1,0,'x',{}})do
 record('list '..vim.inspect(arg),function()return vim.fn.digraph_getlist(arg)end)
end
for _,cmd in ipairs({'digraphs xy 128578','digraphs xy -1','digraphs xx nope','digraphs aa 65'})do
 record(cmd,function()return vim.fn.execute(cmd)end)
end
for _,columns in ipairs({12,40,80})do
 vim.o.columns=columns
 record('listing '..columns,function()return vim.fn.execute('digraphs')end)
end
record('loadkeymap not source',function()return vim.fn.execute('loadkeymap')end)
local file=vim.env.REOVIM_KEYMAP_FIXTURE
assert(file,'missing keymap fixture')
record('source keymap',function()
 vim.cmd.source(file)
 return {vim.fn.maparg('a','l',false,true),vim.fn.maparg('b','l',false,true),vim.b.keymap_name}
end)
vim.bo.iminsert=1;vim.o.statusline='%k'
record('keymap status',function()return vim.api.nvim_eval_statusline('%k',{maxwidth=40})end)
vim.b.keymap_name=42
record('keymap number name',function()return vim.api.nvim_eval_statusline('%k',{maxwidth=40})end)
vim.bo.keymap=''
record('unload',function()return {vim.fn.maparg('a','l'),vim.fn.maparg('b','l'),vim.b.keymap_name or ''}end)
io.write(vim.json.encode(rows))
