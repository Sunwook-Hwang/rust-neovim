local rows={};local bs={}
for i=1,12 do bs[i]=vim.api.nvim_create_buf(true,false);vim.api.nvim_buf_set_lines(bs[i],0,-1,false,{'한글🙂','second'});vim.api.nvim_buf_set_var(bs[i],'probe',i) end
local function check(label)
 local out=vim.fn.getbufinfo();for _,b in ipairs(out) do b.lastused=nil;local expected={};for _,t in ipairs(vim.api.nvim_list_tabpages())do for _,w in ipairs(vim.api.nvim_tabpage_list_wins(t))do if vim.api.nvim_win_get_buf(w)==b.bufnr then expected[#expected+1]=w end end end;assert(vim.deep_equal(b.windows,expected),label..' window order');assert(vim.deep_equal(b, (function()local x=vim.fn.getbufinfo(b.bufnr)[1];x.lastused=nil;return x end)()),label..' selected') end
 rows[#rows+1]={label,out,vim.fn.winrestcmd()}
end
for i=1,4 do vim.cmd('tabnew');vim.api.nvim_win_set_buf(0,bs[i]);vim.cmd('vsplit');vim.api.nvim_win_set_buf(0,bs[i+4]);vim.api.nvim_open_win(bs[i],false,{relative='editor',row=0,col=0,width=2,height=1,focusable=i%2==0,hide=i%2==1}) end
vim.fn.sign_define('Round61',{text='X'});for i,b in ipairs(bs)do vim.fn.sign_place(i,'round61','Round61',b,{lnum=1})end
check('tabs-floats-signs');vim.cmd('tabnext 1');check('switched');vim.api.nvim_win_set_buf(0,bs[12]);check('changed-buffer');vim.cmd('tabclose!');check('closed-tab')
for _,n in ipairs({2^53,2^63-2048,2^63,2^63+2048,-2^63,-2^63-2048,1.25,1/0,0/0})do vim.api.nvim_set_var('boundary',n);local a=vim.api.nvim_get_var('boundary');rows[#rows+1]={'number',tostring(n),type(a),vim.inspect(a)}end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
