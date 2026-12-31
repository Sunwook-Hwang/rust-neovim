-- Call the production edit() function directly with bounded preloaded input.
-- This is a connected controller contract, not a UI/LSP workload or E2E performance test.
local ffi=require('ffi')
ffi.cdef[[
void input_enqueue_raw(const char *,size_t); bool edit(int,bool,int);
typedef struct{char *data;size_t size;} InsertString;
InsertString get_last_insert(void);extern int State;
extern void *curwin; extern int mouse_grid,mouse_row,mouse_col; void default_grid_alloc(void); void win_grid_alloc(void *);
]]
local records={}
local patterns={'<PageUp>x','<PageDown>x','<Up><Down>x','<S-Left><S-Right>x','<C-Home>x<C-End>y','<C-Y><C-E>x','<ScrollWheelUp>x','<ScrollWheelDown>x','<LeftMouse>x<LeftDrag><LeftRelease>','xyz','🙂界é','xy<BS>Z','one two<C-W>Z','xy<C-U>Z','<Tab>x','<C-V>065','<C-K>ae','xy<Left>Z','<Home>z<End>x','<C-R>a','<CR>x','<C-T>x<C-D>y','<C-Y><C-E>','x<C-G>uY'}
local texts={'','abc','  word','🙂界é','\ttext'}
for _,text in ipairs(texts)do
 for _,mode in ipairs({'i','R','V'})do
  for _,option in ipairs({'plain','spaces','smart','variable','restricted','shift'})do
   for _,pattern in ipairs(patterns)do
    local b=vim.api.nvim_create_buf(false,true)
    vim.api.nvim_set_current_buf(b)
    vim.api.nvim_buf_set_lines(b,0,-1,true,{'first🙂',text,'last界'})
    vim.api.nvim_win_set_cursor(0,{2,0})
    vim.bo.formatoptions='';vim.bo.textwidth=0;vim.bo.autoindent=false;vim.bo.cindent=false;vim.bo.smartindent=false
    vim.bo.expandtab=option=='spaces';vim.bo.tabstop=4;vim.bo.softtabstop=option=='plain' and 0 or option=='shift' and -1 or 3;vim.bo.varsofttabstop=option=='variable' and '2,3' or '';vim.bo.vartabstop=option=='variable' and '3,5' or '';vim.bo.shiftwidth=2
    vim.o.smarttab=option=='smart';vim.o.backspace=option=='restricted' and '' or 'indent,eol,start';vim.o.showmode=false
    vim.wo.foldenable=false;vim.wo.wrap=false;vim.wo.virtualedit=''
    vim.fn.setreg('a',{'REG','🙂'},'v')
    local input=vim.api.nvim_replace_termcodes(pattern..'<Esc>',true,false,true)
    ffi.C.default_grid_alloc();ffi.C.win_grid_alloc(ffi.C.curwin);ffi.C.mouse_grid=1;ffi.C.mouse_row=1;ffi.C.mouse_col=2;
   ffi.C.input_enqueue_raw(input,#input)
    local count=(pattern=='xyz' or pattern=='<Tab>x')and 2 or 1
    local result=ffi.C.edit(mode:byte(),false,count)
    local insert=ffi.C.get_last_insert()
    local bytes=insert.data~=nil and ffi.string(insert.data,insert.size)or ''
    local hex=bytes:gsub('.',function(c)return string.format('%02x',c:byte())end)
    records[#records+1]={text..':'..mode..':'..option..':'..pattern,result,vim.api.nvim_buf_get_lines(b,0,-1,true),vim.api.nvim_win_get_cursor(0),tonumber(ffi.C.State),hex}
    vim.api.nvim_buf_delete(b,{force=true})
   end
  end
 end
end
io.write(vim.json.encode(records))
