-- Production completion stop: cursor movement at ASCII and multibyte boundaries.
jit.off()
local ffi=require('ffi')
ffi.cdef[[extern int State;extern bool arrow_used;bool ins_compl_cancel(void);void ins_compl_clear(void);]]
local rows={}
vim.bo.cindent=false;vim.bo.autoindent=false;vim.bo.textwidth=0;vim.bo.formatoptions=''
vim.o.completeopt='menuone';vim.bo.completeopt='';vim.o.shortmess='cC'
local events={}
vim.api.nvim_create_autocmd({'CompleteDonePre','CompleteDone'}, {callback=function(ev)
 events[#events+1]={ev.event,vim.deepcopy(vim.v.completed_item)}
end})
for _,text in ipairs({'a','ab',' ','\t','한','🙂','e\204\129','a🙂b','\255ab',''}) do
 for _,options in ipairs({'menuone','menuone,preinsert','longest'}) do
  vim.o.completeopt=options
  ffi.C.ins_compl_clear()
  vim.api.nvim_buf_set_lines(0,0,-1,false,{text})
  vim.api.nvim_win_set_cursor(0,{1,#text})
  local old_state,old_arrow=ffi.C.State,ffi.C.arrow_used
  ffi.C.State=16;ffi.C.arrow_used=true;events={}
  vim.fn.complete(1,{text..'one',text..'two'})
  local before=vim.api.nvim_win_get_cursor(0)
  local result=ffi.C.ins_compl_cancel()
  rows[#rows+1]={text,options,result,before,vim.api.nvim_win_get_cursor(0),vim.api.nvim_get_current_line(),vim.deepcopy(events),vim.deepcopy(vim.v.completed_item)}
  ffi.C.State=old_state;ffi.C.arrow_used=old_arrow
 end
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT)
