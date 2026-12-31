-- Atomic Ex controller contracts, isolated from user configuration and files.
local rows={}
local function emit(...) rows[#rows+1]={...} end
local function reset()
 vim.cmd('filetype plugin indent off')
 vim.cmd('silent! only!');vim.cmd('silent! %bwipeout!');vim.cmd('enew!')
 vim.bo.swapfile=false;vim.bo.undolevels=-1
 vim.api.nvim_buf_set_lines(0,0,-1,false,{'alpha one','beta two','gamma three','delta four','epsilon five'})
 vim.bo.undolevels=1000;vim.bo.modified=false
 vim.api.nvim_win_set_cursor(0,{3,2});vim.fn.setreg("a", "REGISTER\n", "V");vim.v.errmsg=''
end
local function state()
 local cursor=vim.api.nvim_win_get_cursor(0)
 local wins={};for _,w in ipairs(vim.api.nvim_tabpage_list_wins(0))do
  wins[#wins+1]={vim.api.nvim_win_get_width(w),vim.api.nvim_win_get_height(w),vim.api.nvim_get_option_value('previewwindow',{win=w})}
 end
 local tabs={};for _,t in ipairs(vim.api.nvim_list_tabpages())do tabs[#tabs+1]=#vim.api.nvim_tabpage_list_wins(t) end
 return {lines=vim.api.nvim_buf_get_lines(0,0,-1,false),cursor=cursor,register=vim.fn.getreg('a'),register_type=vim.fn.getregtype('a'),modified=vim.bo.modified,filetype=vim.bo.filetype,wins=wins,tabs=tabs,tabnr=vim.fn.tabpagenr(),hlsearch=vim.v.hlsearch,errmsg=vim.v.errmsg}
end
local commands={
 '1,3print','1,3number','1,3list','1,3#','1,3=','0print','99print','3,1print',
 '1,2yank a','2delete a','1,3>','1,3<','0put a','2put a','2put! a','2iput a','1,3join','1,3join!',
 '1,2copy 4','1,2move 5','1,2move 1','1,3snomagic/a/Z/','1,3smagic/a/Z/','2mark a','2k b',
 'undo','undo 1','redo','earlier 1','later 1','earlier 1s','earlier 1m','earlier 1h','earlier 1d','earlier 1f','earlier bad',
 '1,3fold','1,3foldopen','1,3foldclose','1,3foldopen!','1,3foldclose!','1,3folddoclosed let g:fold_seen=get(g:,"fold_seen",0)+1',
 '1,3folddoopen let g:fold_seen=get(g:,"fold_seen",0)+1','digraphs','digraphs AB 123','digraphs AB',
 'filetype','filetype on','filetype off','filetype detect','filetype plugin on','filetype plugin off','filetype indent on','filetype indent off','filetype plugin indent on','filetype invalid',
 'setfiletype lua','setfiletype FALLBACK text','setfiletype unknown','colorscheme','colorscheme default','colorscheme nonexistent_port_fixture','highlight','highlight PortFixture guifg=#123456','highlight clear PortFixture',
 'nohlsearch','redraw','redraw!','redrawstatus','redrawstatus!','redrawtabline','stopinsert','startinsert','startinsert!','startreplace','startgreplace','mode',
 'swapname','recover','read missing-port-fixture','read! missing-port-fixture','pclose','close','only','resize 5','vertical resize 20','winsize 60 12',
 'bnext','bprevious','brewind','blast','bmodified','bunload','pbuffer','hide','tabnext','tabprevious','tabmove 0','tabclose','tabonly',
 'tag missing_port_fixture','stag missing_port_fixture','ptag missing_port_fixture','checkpath','checkpath!','autocmd PortMissing','doautocmd User PortMissing',
 'goto 4','fclose','popup missing_port_fixture','preserve','nosuchmodifier'
}
for _,cmd in ipairs(commands)do
 reset();vim.cmd('set foldmethod=manual nohlsearch');vim.g.fold_seen=0
 local ok,result=pcall(vim.api.nvim_exec2,cmd,{output=true})
 emit(cmd,ok,result,state(),vim.g.fold_seen)
end
local setups={
 {'split | split','close'}, {'vsplit | split','only'}, {'split','resize +3'}, {'vsplit','vertical resize -3'},
 {'pedit!','pclose'}, {'tabnew | tabnew','tabnext 1'}, {'tabnew | tabnew','tabprevious'},
 {'tabnew | tabnew','tabmove -1'}, {'tabnew | tabnew','tabmove $'}, {'tabnew | tabnew','tabclose 1'},
 {'tabnew | tabnew','tabonly 2'}, {'badd fixture-a | badd fixture-b','bnext'},
 {'badd fixture-a | badd fixture-b','blast'}, {'badd fixture-a | badd fixture-b','brewind'},
 {'setfiletype lua','setfiletype python'}, {'setfiletype lua','setfiletype FALLBACK python'},
 {'1,2fold','1,5foldopen!'}, {'1,2fold','1,5folddoclosed let g:fold_seen=get(g:,"fold_seen",0)+1'},
 {'autocmd User PortContract let g:contract_event=get(g:,"contract_event",0)+1','doautocmd User PortContract'},
}
for _,case in ipairs(setups)do
 while #vim.api.nvim_list_tabpages()>1 do vim.cmd('tabclose!') end
 reset();vim.g.fold_seen=0;vim.g.contract_event=0
 local setupok,setuperr=pcall(vim.cmd,case[1]);local ok,result=pcall(vim.api.nvim_exec2,case[2],{output=true})
 emit(case,setupok,setupok and '' or setuperr,ok,result,state(),vim.g.fold_seen,vim.g.contract_event)
 vim.cmd('autocmd! User PortContract')
end
-- Real getline callbacks and nested loop cookies, with repeated source-line reads.
for _,source in ipairs({
 'let g:r=[]\nfor i in range(3)\ncall add(g:r,i)\nendfor',
 'let g:r=[]\nfor i in range(3)\nfor j in range(2)\ncall add(g:r,[i,j])\nendfor\nendfor',
 'let g:r=[]\nlet i=0\nwhile i<4\nlet i+=1\nif i==2\ncontinue\nendif\ncall add(g:r,i)\nendwhile',
 'let g:r=[]\nfor i in range(3)\ntry\nthrow "fixture"\ncatch /fixture/\ncall add(g:r,i)\nfinally\ncall add(g:r,-i)\nendtry\nendfor',
})do reset();local ok,result=pcall(vim.api.nvim_exec2,source,{output=true});emit('getline',source,ok,result,vim.g.r) end
-- Read/Shada/undo-file services use only fixture files.
while #vim.api.nvim_list_tabpages()>1 do vim.cmd('tabclose!') end
local dir=vim.env.REOVIM_FIXTURE
vim.fn.writefile({'loaded one','loaded two'},dir..'/input')
for _,cmd in ipairs({'read '..dir..'/input','0read '..dir..'/input','read ++edit '..dir..'/input','edit '..dir..'/input','wshada! '..dir..'/shada','rshada! '..dir..'/shada','wundo! '..dir..'/undo','rundo '..dir..'/undo'})do
 reset();local ok,result=pcall(vim.api.nvim_exec2,cmd,{output=true});emit('files',cmd,ok,result,state())
end

local ffi=require('ffi')
ffi.cdef[[typedef struct {
  char *arg;                    
  char **args;                  
  size_t *arglens;              
  size_t argc;                  
  char *nextcmd;                
  char *cmd;                    
  char **cmdlinep;              
  char *cmdline_tofree;         
  int cmdidx;              
  uint32_t argt;                
  int skip;                     
  int forceit;                  
  int addr_count;               
  int32_t line1;               
  int32_t line2;               
  int addr_type;         
  int flags;                    
  char *do_ecmd_cmd;            
  int32_t do_ecmd_lnum;        
  int append;                   
  int usefilter;                
  int amount;                   
  int regname;                  
  int force_bin;                
  int read_edit;                
  int mkdir_p;                  
  int force_ff;                 
  int force_enc;                
  int bad_char;                 
  int useridx;                  
  char *errmsg;                 
  void * ea_getline;        
  void *cookie;                 
  void *cstack;             } exarg_T;
void set_cmd_count(exarg_T *,int32_t,bool); int32_t get_cmd_default_range(exarg_T *);void set_cmd_dflall_range(exarg_T *);char *invalid_range(exarg_T *);
int excmd_get_cmdidx(const char *,size_t);
]]
-- Direct original function calls cover address domains and arithmetic boundaries.
reset()
for addr=0,11 do
 for _,line in ipairs({0,1,5,6,2147483640})do
  for _,count in ipairs({1,2,7,2147483647})do
   for _,validate in ipairs({false,true})do
    local e=ffi.new('exarg_T');e.addr_type=addr;e.line1=1;e.line2=line;e.addr_count=1
    ffi.C.set_cmd_count(e,count,validate);emit('count',addr,line,count,validate,e.line1,e.line2,e.addr_count)
   end
  end
 end
 for _,a in ipairs({-1,0,1,5,6})do for _,b in ipairs({-1,0,1,5,6})do
  for _,cmd in ipairs({'print','diffget','diffput'})do
   local e=ffi.new('exarg_T');e.addr_type=addr;e.line1=a;e.line2=b;e.addr_count=1;e.argt=1;e.cmdidx=ffi.C.excmd_get_cmdidx(cmd,#cmd)
   local error=ffi.C.invalid_range(e);emit('range',addr,a,b,cmd,error~=nil and ffi.string(error) or '')
  end
 end end
 if addr~=4 and addr~=7 and addr~=11 then
  local e=ffi.new('exarg_T');e.addr_type=addr;e.line1=3;e.line2=5
  emit('default',addr,ffi.C.get_cmd_default_range(e))
  ffi.C.set_cmd_dflall_range(e);emit('all',addr,e.line1,e.line2)
 end
end

local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
