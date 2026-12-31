-- Direct production edit controller, bounded preloaded input; no attached UI/E2E.
jit.off()
local ffi=require('ffi')
ffi.cdef[[void input_enqueue_raw(const char *,size_t);bool edit(int,bool,int);]]
local rows={}
local commands={
 {'let g:insert_owner_result=17',17},
 {'let g:insert_owner_result=2 | let g:insert_owner_result+=3',5},
 {"execute 'let g:insert_owner_result=23'",23},
 {'let g:insert_owner_result=0 | for n in range(3) | let g:insert_owner_result+=n | endfor',3},
}
for _,text in ipairs({'abc','한🙂é'})do for _,mode in ipairs({'i','R'})do for _,case in ipairs(commands)do
 local b=vim.api.nvim_create_buf(false,true);vim.api.nvim_set_current_buf(b)
 vim.api.nvim_buf_set_lines(b,0,-1,true,{text});vim.api.nvim_win_set_cursor(0,{1,0})
 vim.bo.formatoptions='';vim.bo.textwidth=0;vim.o.showmode=false;vim.o.belloff='all';vim.wo.foldenable=false;vim.wo.wrap=false
 vim.g.insert_owner_result=-1
 local input=vim.api.nvim_replace_termcodes('<Cmd>'..case[1]..'<CR>x<Esc>',true,false,true)
 ffi.C.input_enqueue_raw(input,#input);local result=ffi.C.edit(mode:byte(),false,1)
 assert(vim.g.insert_owner_result==case[2])
 rows[#rows+1]={text,mode,case[1],result,vim.g.insert_owner_result,vim.api.nvim_buf_get_lines(b,0,-1,true),vim.api.nvim_win_get_cursor(0)}
 vim.api.nvim_buf_delete(b,{force=true})
end end end
io.stdout:write(vim.json.encode(rows))
