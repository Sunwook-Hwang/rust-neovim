-- Direct completion consumers on initialized production state; no UI/key loop.
jit.off()
local ffi=require('ffi')
ffi.cdef[[bool ins_compl_accept_char(int);char *find_word_end(char *);extern int State;bool ins_compl_cancel(void);void ins_compl_clear(void);]]
local C=ffi.C
local rows={}
local ns=vim.api.nvim_create_namespace('completion-owner-contract')
for _,keyword in ipairs({'@,48-57,_,192-255','@,48-57,_','48-57','@,48-57,_,45'})do
 vim.bo.iskeyword=keyword
 for _,c in ipairs({0,9,32,45,48,65,95,127,128,255,0x301,0x3b1,0x754c,0x1f642})do
  rows[#rows+1]={'accept',keyword,c,C.ins_compl_accept_char(c)}
 end
 for _,s in ipairs({'alpha beta','foo-bar','123_abc','한글 test','🙂🙂 test','e\204\129clair','مرحبا x','\255ab',''})do
  local text=ffi.new('char[?]',#s+1,s)
  rows[#rows+1]={'word_end',keyword,s,tonumber(C.find_word_end(text)-text)}
 end
end
local events={}
vim.api.nvim_create_autocmd({'CompleteDonePre','CompleteDone'}, {callback=function(ev)
 events[#events+1]={ev.event,vim.deepcopy(vim.v.completed_item)}
end})
for _,opts in ipairs({'menuone','menuone,preinsert','longest','menuone,fuzzy'})do
 for _,items in ipairs({{'alpha','alpine','🙂'},{{word='alpha',abbr='A',menu='M',kind='K',info='I',user_data={id=7}},{word='alpine',user_data=42}}})do
  vim.o.completeopt=opts;vim.bo.completeopt=''
  vim.api.nvim_buf_set_lines(0,0,-1,false,{'al'})
  vim.api.nvim_win_set_cursor(0,{1,2})
  local old=C.State;C.State=16;events={}
  vim.fn.complete(1,items)
  local info=vim.fn.complete_info({'mode','selected','items'})
  local cancelled=C.ins_compl_cancel()
  C.ins_compl_clear();C.State=old
  rows[#rows+1]={'complete',opts,info,cancelled,vim.api.nvim_get_current_line(),vim.deepcopy(events),vim.deepcopy(vim.v.completed_item)}
 end
end
-- Bounded direct completion controllers exercise real buffer scans, fuzzy/line search,
-- indentation and undo permissions without entering an editor key loop.
ffi.cdef[[int ins_complete(int,bool);bool ins_compl_prep(int);void ins_ctrl_x(void);]]
vim.o.shortmess='cC'
vim.o.ignorecase=true;vim.o.smartcase=true
vim.bo.complete='.'
for _,opts in ipairs({'menuone','menuone,fuzzy','longest'})do
 for _,whole in ipairs({false,true})do
  vim.o.completeopt=opts;vim.bo.completeopt='';vim.bo.tabstop=4
  vim.bo.vartabstop='3,5';vim.bo.iskeyword='@,48-57,_'
  vim.api.nvim_buf_set_lines(0,0,-1,false,{'  alpha alpine','\tbeta alphabet','  al'})
  vim.api.nvim_win_set_cursor(0,{3,4})
  vim.api.nvim_buf_clear_namespace(0,ns,0,-1)
  vim.api.nvim_buf_set_extmark(0,ns,2,2,{id=1,right_gravity=false,end_row=2,end_col=4,end_right_gravity=true})
  local old=C.State;C.State=16;events={}
  if whole then C.ins_ctrl_x();C.ins_compl_prep(12)end
  local result=C.ins_complete(whole and 12 or 14,false)
  local info=vim.fn.complete_info({'mode','selected','items'})
  local lines=vim.api.nvim_buf_get_lines(0,0,-1,false)
  local cancelled=C.ins_compl_cancel();C.ins_compl_prep(32);C.ins_compl_clear();C.State=old
  rows[#rows+1]={'scan',opts,whole,result,info,lines,cancelled,vim.deepcopy(events),vim.api.nvim_buf_get_extmarks(0,ns,0,-1,{details=true})}
 end
end
local calls={}
_G.completion_owner=function(findstart,base)
 calls[#calls+1]={findstart,base}
 if findstart==1 then return 0 end
 return {{word='alpha',user_data={owner=1}},'alpine'}
end
vim.bo.complete='F';vim.bo.completefunc='v:lua.completion_owner'
vim.api.nvim_buf_set_lines(0,0,-1,false,{'al'});vim.api.nvim_win_set_cursor(0,{1,2})
local old=C.State;C.State=16;events={}
local result=C.ins_complete(14,false)
local info=vim.fn.complete_info({'mode','selected','items'})
C.ins_compl_cancel();C.ins_compl_prep(32);C.ins_compl_clear();C.State=old
assert(#calls>=2,'completefunc contract did not invoke both phases')
rows[#rows+1]={'callback',calls,result,info,vim.deepcopy(events)}
io.write(vim.json.encode(rows))
