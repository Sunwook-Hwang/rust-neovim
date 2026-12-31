-- Production function contracts; no UI/key-driving workload.
local ffi=require('ffi')
ffi.cdef[[
 typedef struct{char *data;size_t size;} PortString;
 PortString get_last_insert(void);void set_last_insert(int);char *get_last_insert_save(void);void free_last_insert(void);void xfree(void *);
 void replace_push_nul(void);void replace_join(int);void replace_push(char *,size_t);
 int save_batch_count(void);void restore_batch_count(int);void start_batch_changes(void);void end_batch_changes(void);
 bool get_can_cindent(void);void set_can_cindent(bool);bool ins_need_undo_get(void);
 void compl_status_clear(void);bool compl_status_adding(void);bool compl_status_sol(void);
 bool ctrl_x_mode_cmdline(void);bool ctrl_x_mode_dictionary(void);bool ctrl_x_mode_files(void);bool ctrl_x_mode_function(void);bool ctrl_x_mode_line_or_eval(void);bool ctrl_x_mode_none(void);bool ctrl_x_mode_normal(void);bool ctrl_x_mode_not_defined_yet(void);bool ctrl_x_mode_omni(void);bool ctrl_x_mode_path_defines(void);bool ctrl_x_mode_path_patterns(void);bool ctrl_x_mode_register(void);bool ctrl_x_mode_scroll(void);bool ctrl_x_mode_spell(void);bool ctrl_x_mode_tags(void);bool ctrl_x_mode_thesaurus(void);bool ctrl_x_mode_whole_line(void);
 unsigned get_cot_flags(void);bool ins_compl_active(void);bool ins_compl_enter_selects(void);bool ins_compl_has_shown_match(void);bool ins_compl_interrupted(void);bool ins_compl_is_match_selected(void);char *ins_compl_leader(void);int ins_compl_len(void);int ins_compl_col(void);bool ins_compl_long_shown_match(void);bool ins_compl_preinsert_effect(void);bool ins_compl_preinsert_longest(void);bool ins_compl_used_match(void);bool ins_compl_win_active(void *);void ins_compl_enable_autocomplete(void);void ins_compl_init_get_longest(void);
]]
ffi.cdef[[
PortString reovim_get_last_insert(const void *);
void reovim_set_last_insert(int,const void *);
char * reovim_get_last_insert_save(const void *);
void reovim_replace_push_nul(const void *);
void reovim_replace_join(int,const void *);
void reovim_replace_push(char *,size_t,const void *);
bool reovim_get_can_cindent(const void *);
void reovim_set_can_cindent(bool,const void *);
bool reovim_ins_need_undo_get(const void *);
void reovim_compl_status_clear(const void *);
bool reovim_compl_status_adding(const void *);
bool reovim_compl_status_sol(const void *);
bool reovim_ctrl_x_mode_cmdline(const void *);
bool reovim_ctrl_x_mode_dictionary(const void *);
bool reovim_ctrl_x_mode_files(const void *);
bool reovim_ctrl_x_mode_function(const void *);
bool reovim_ctrl_x_mode_line_or_eval(const void *);
bool reovim_ctrl_x_mode_none(const void *);
bool reovim_ctrl_x_mode_normal(const void *);
bool reovim_ctrl_x_mode_not_defined_yet(const void *);
bool reovim_ctrl_x_mode_omni(const void *);
bool reovim_ctrl_x_mode_path_defines(const void *);
bool reovim_ctrl_x_mode_path_patterns(const void *);
bool reovim_ctrl_x_mode_register(const void *);
bool reovim_ctrl_x_mode_scroll(const void *);
bool reovim_ctrl_x_mode_spell(const void *);
bool reovim_ctrl_x_mode_tags(const void *);
bool reovim_ctrl_x_mode_thesaurus(const void *);
bool reovim_ctrl_x_mode_whole_line(const void *);
unsigned reovim_get_cot_flags(const void *);
bool reovim_ins_compl_active(const void *);
bool reovim_ins_compl_enter_selects(const void *);
bool reovim_ins_compl_has_shown_match(const void *);
bool reovim_ins_compl_interrupted(const void *);
bool reovim_ins_compl_is_match_selected(const void *);
char * reovim_ins_compl_leader(const void *);
int reovim_ins_compl_len(const void *);
int reovim_ins_compl_col(const void *);
bool reovim_ins_compl_long_shown_match(const void *);
bool reovim_ins_compl_preinsert_effect(const void *);
bool reovim_ins_compl_preinsert_longest(const void *);
bool reovim_ins_compl_used_match(const void *);
bool reovim_ins_compl_win_active(void *,const void *);
void reovim_ins_compl_enable_autocomplete(const void *);
void reovim_ins_compl_init_get_longest(const void *);
extern const char reovim_complete_host[1];
extern const char reovim_edit_host[1];
]]
local hosts={get_last_insert='reovim_edit_host',set_last_insert='reovim_edit_host',get_last_insert_save='reovim_edit_host',replace_push_nul='reovim_edit_host',replace_join='reovim_edit_host',replace_push='reovim_edit_host',get_can_cindent='reovim_edit_host',set_can_cindent='reovim_edit_host',ins_need_undo_get='reovim_edit_host',compl_status_clear='reovim_complete_host',compl_status_adding='reovim_complete_host',compl_status_sol='reovim_complete_host',ctrl_x_mode_cmdline='reovim_complete_host',ctrl_x_mode_dictionary='reovim_complete_host',ctrl_x_mode_files='reovim_complete_host',ctrl_x_mode_function='reovim_complete_host',ctrl_x_mode_line_or_eval='reovim_complete_host',ctrl_x_mode_none='reovim_complete_host',ctrl_x_mode_normal='reovim_complete_host',ctrl_x_mode_not_defined_yet='reovim_complete_host',ctrl_x_mode_omni='reovim_complete_host',ctrl_x_mode_path_defines='reovim_complete_host',ctrl_x_mode_path_patterns='reovim_complete_host',ctrl_x_mode_register='reovim_complete_host',ctrl_x_mode_scroll='reovim_complete_host',ctrl_x_mode_spell='reovim_complete_host',ctrl_x_mode_tags='reovim_complete_host',ctrl_x_mode_thesaurus='reovim_complete_host',ctrl_x_mode_whole_line='reovim_complete_host',get_cot_flags='reovim_complete_host',ins_compl_active='reovim_complete_host',ins_compl_enter_selects='reovim_complete_host',ins_compl_has_shown_match='reovim_complete_host',ins_compl_interrupted='reovim_complete_host',ins_compl_is_match_selected='reovim_complete_host',ins_compl_leader='reovim_complete_host',ins_compl_len='reovim_complete_host',ins_compl_col='reovim_complete_host',ins_compl_long_shown_match='reovim_complete_host',ins_compl_preinsert_effect='reovim_complete_host',ins_compl_preinsert_longest='reovim_complete_host',ins_compl_used_match='reovim_complete_host',ins_compl_win_active='reovim_complete_host',ins_compl_enable_autocomplete='reovim_complete_host',ins_compl_init_get_longest='reovim_complete_host'}
local C=setmetatable({},{__index=function(_,name)
 local ok,f=pcall(function()return ffi.C[name]end);if ok then return f end
 local host=assert(hosts[name],name);local rf=ffi.C['reovim_'..name];return function(...)local args={...};args[#args+1]=ffi.C[host];return rf(unpack(args))end
end});local report={}
local function row(name,value)report[#report+1]={name,value}end
local function hex(s)return (s:gsub('.',function(c)return('%02x'):format(c:byte())end))end
for _,c in ipairs({0,1,9,10,22,27,31,32,48,57,127,128,255,0x301,0xd800,0xffff,0x1f642,0x110000})do
 C.set_last_insert(c);local s=C.get_last_insert();row('last '..c,{tonumber(s.size),hex(ffi.string(s.data,s.size))});local p=C.get_last_insert_save();row('saved '..c,hex(ffi.string(p)));C.xfree(p)
end
-- Unreferenced free_last_insert can be removed by Native linker; extracted contract covers it.
for _,b in ipairs({false,true,false})do C.set_can_cindent(b);row('cindent',C.get_can_cindent())end
row('undo-needed',C.ins_need_undo_get())
C.compl_status_clear();row('status',{C.compl_status_adding(),C.compl_status_sol()})
for _,name in ipairs({'cmdline','dictionary','files','function','line_or_eval','none','normal','not_defined_yet','omni','path_defines','path_patterns','register','scroll','spell','tags','thesaurus','whole_line'})do row('mode '..name,C['ctrl_x_mode_'..name]())end
for _,options in ipairs({'menu','menuone','menu,preinsert','menu,preinsert,fuzzy','longest','longest,preinsert','longest,fuzzy'})do
 vim.o.completeopt=options;vim.bo.completeopt='';row('global flags '..options,tonumber(C.get_cot_flags()));vim.bo.completeopt='menu,preinsert';row('local flags '..options,tonumber(C.get_cot_flags()));vim.bo.completeopt='';
 C.ins_compl_init_get_longest();row('before auto '..options,C.ins_compl_preinsert_longest());C.ins_compl_enable_autocomplete();row('auto '..options,C.ins_compl_preinsert_longest())
end
for _,name in ipairs({'active','enter_selects','has_shown_match','interrupted','is_match_selected','long_shown_match','preinsert_effect','used_match'})do row('completion '..name,C['ins_compl_'..name]())end
row('completion location',{tonumber(C.ins_compl_len()),tonumber(C.ins_compl_col()),C.ins_compl_win_active(nil)})
-- Direct complete()/cancel controller calls in initialized Native buffer state.
vim.o.showmode=false
ffi.cdef[[extern int State;bool ins_compl_cancel(void);bool reovim_ins_compl_cancel(const void *);]]
for _,opts in ipairs({'menuone','menuone,preinsert','longest','menuone,fuzzy'})do
 vim.o.completeopt=opts;vim.bo.completeopt='';vim.api.nvim_buf_set_lines(0,0,-1,false,{'al'});vim.api.nvim_win_set_cursor(0,{1,2});local old=ffi.C.State;ffi.C.State=16
 local ok,result=pcall(function()vim.fn.complete(1,{'alpha','alpine','🙂'});local info=vim.fn.complete_info({'mode','selected','items'});return{info,ffi.C.ins_compl_cancel(),vim.api.nvim_get_current_line()}end)
 ffi.C.State=old;row('complete controller '..opts,{ok,result})
end
-- Ex mapping controller entry contracts, including clear syntax and abbreviation paths.
for _,cmd in ipairs({'nnoremap ZX mapping','inoreabbrev zz abbreviation','mapclear bogus','abclear <buffer>','nmapclear <buffer>','nmapclear','iabclear'})do
 local ok,err=pcall(vim.cmd,cmd);row('ex '..cmd,{ok,ok and {vim.fn.maparg('ZX','n'),vim.fn.maparg('zz','i',true)}or tostring(err):gsub('input_remaining_native_probe.lua:%d+:','probe:')})
end
local paste={{'clip','🙂',''},'V'};local copies={}
vim.g.clipboard={name='port-contract',copy={['+']=function(lines,kind)copies[#copies+1]={'+',lines,kind}end,['*']=function(lines,kind)copies[#copies+1]={'*',lines,kind}end},paste={['+']=function()return paste end,['*']=function()return paste end},cache_enabled=0}
vim.fn['provider#clipboard#Executable']()
for _,kind in ipairs({'v','V','\0225'})do vim.fn.setreg('+',{'A','🙂',''},kind);row('copy '..kind,vim.deepcopy(copies));copies={}end
for _,value in ipairs({{{'x','🙂'},'v'},{{'x',''},'V'},{{'x','🙂'},'\022'},{{},'v'},{{'x'},''},{{'x'},'bad'},{{1},'v'},0})do
 paste=value;local ok,result=pcall(function()return{vim.fn.getreg('+',1,true),vim.fn.getregtype('+')}end);row('paste '..vim.inspect(value),{ok,result})
end
paste={{'batch'},'v'};vim.o.clipboard='unnamedplus';copies={}
for _,n in ipairs({0,1,2,3})do
 for _=1,n do C.start_batch_changes()end
 vim.fn.setreg('"',{'delay'..n},'v');local saved=C.save_batch_count();row('saved batch '..n,{tonumber(saved),vim.deepcopy(copies)});C.restore_batch_count(saved)
 for _=1,n do C.end_batch_changes()end
 row('ended batch '..n,vim.deepcopy(copies));copies={}
end
vim.o.clipboard='';io.write(vim.json.encode(report));vim.cmd('qa!')
