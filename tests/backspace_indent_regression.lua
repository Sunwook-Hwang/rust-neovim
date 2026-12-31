-- Regression: indentation deletion must follow original C; includes undo/redo.
local ffi=require('ffi')
ffi.cdef[[void input_enqueue_raw(const char *,size_t); bool edit(int,bool,int);]]
local records={}
vim.o.showmode=false
for _,text in ipairs({'',' ','  ','    ','        ','\t','\t  ','x ','x\t','abc','한🙂é','  word','\tword'}) do
for _,ts in ipairs({2,4,8}) do
for _,sts in ipairs({0,2,3,-1}) do
for _,smart in ipairs({false,true}) do
for _,expand in ipairs({false,true}) do
for _,mode in ipairs({'A','R','V'}) do
for _,variable in ipairs({false,true}) do
for _,key in ipairs({'<BS>','<C-H>','<Del>','<C-W>','<C-U>','<BS><BS>'}) do
local b=vim.api.nvim_create_buf(false,true);vim.api.nvim_set_current_buf(b)
vim.api.nvim_buf_set_lines(b,0,-1,true,{'first',text,'last'});vim.api.nvim_win_set_cursor(0,{2,#text})
vim.bo.tabstop=ts;vim.bo.softtabstop=sts;vim.bo.shiftwidth=4;vim.bo.expandtab=expand
vim.bo.autoindent=true;vim.bo.cindent=false;vim.bo.smartindent=false;vim.bo.formatoptions='';vim.o.smarttab=smart;vim.o.backspace='indent,eol,start';vim.bo.vartabstop=variable and '3,5' or '';vim.bo.varsofttabstop=variable and '2,3' or ''
local input=vim.api.nvim_replace_termcodes(key..'<Esc>',true,false,true);ffi.C.input_enqueue_raw(input,#input)
local ok=ffi.C.edit(mode:byte(),false,1)
local edited=vim.api.nvim_buf_get_lines(b,0,-1,true);local cursor=vim.api.nvim_win_get_cursor(0)
vim.cmd('silent undo');local undone=vim.api.nvim_buf_get_lines(b,0,-1,true)
vim.cmd('silent redo');local redone=vim.api.nvim_buf_get_lines(b,0,-1,true)
records[#records+1]={text,ts,sts,smart,expand,mode,variable,key,ok,edited,cursor,undone,redone}
vim.api.nvim_buf_delete(b,{force=true})
end end end end end end end end
io.write(vim.json.encode(records))
