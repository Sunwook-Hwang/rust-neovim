-- Exercise incoming API adapters through their actual callers.
local rows={}
local function record(name,fn)
 local value=fn();assert(value,name);rows[#rows+1]={name,value}
end
local a=vim.api
record('parser list object',function()return vim.deep_equal(a.nvim_eval('[1, {"x": "한"}]'),{1,{x='한'}})end)
record('parser string object',function()return a.nvim_eval('"한🙂"')=='한🙂'end)
local b=a.nvim_create_buf(false,true)
local w=a.nvim_get_current_win()
record('window handle',function()return vim.fn.win_getid()==w end)
record('invalid window',function()return vim.fn.win_id2win(2147483647)==0 end)
record('layout',function()return vim.fn.winlayout()[1]=='leaf' end)
for _,scope in ipairs({'b','w','t'})do
 record('Lua scope '..scope,function()local vars=vim[scope];vars.incoming_contract={text='한',list={1,2}};local ok=vim.deep_equal(vars.incoming_contract,{text='한',list={1,2}});vars.incoming_contract=nil;return ok end)
end
record('invalid Lua buffer scope',function()return not pcall(function()return vim.b[2147483647].incoming_contract end)end)
record('Lua exception restored',function()local ok=pcall(vim.cmd,'throw "incoming"');return not ok and a.nvim_eval('1+2')==3 end)
record('context load',function()vim.g.incoming_contract=17;local c=a.nvim_get_context({types={'gvars'}});vim.g.incoming_contract=42;a.nvim_load_context(c);local ok=vim.g.incoming_contract==17;vim.g.incoming_contract=nil;return ok end)
record('mapping dictionary conversion',function()vim.keymap.set('n','<F29>',function()end,{buffer=b,desc='한'});local maps=a.nvim_buf_get_keymap(b,'n');local ok=#maps==1 and maps[1].desc=='한' and type(maps[1].callback)=='function';vim.keymap.del('n','<F29>',{buffer=b});return ok end)
record('command metadata allocations',function()a.nvim_create_user_command('IncomingContract',function()end,{desc='한',nargs='*'});local c=a.nvim_get_commands({}).IncomingContract;local ok=c and c.nargs=='*' and c.definition=='한';a.nvim_del_user_command('IncomingContract');return ok end)
record('Vimscript input feed',function()a.nvim_set_current_buf(b);a.nvim_buf_set_lines(b,0,-1,false,{''});vim.fn.feedkeys('iabc'..a.nvim_replace_termcodes('<Esc>',true,false,true),'xt');return a.nvim_buf_get_lines(b,0,-1,false)[1]=='abc' end)
a.nvim_buf_delete(b,{force=true})
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close()
