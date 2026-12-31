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
char *skip_cmd_arg(char *,bool); char *find_nextcmd(const char *); char *check_nextcmd(char *);
bool checkforcmd(char **,const char *,int); char *getargcmd(char **); int getargopt(exarg_T *); int get_bad_opt(const char *,exarg_T *);
int excmd_get_cmdidx(const char *,size_t); uint32_t excmd_get_argt(int); int cmd_exists(const char *);
char *find_ex_command(exarg_T *,int *); char *find_excmd_after_range(exarg_T *);
bool is_loclist_cmd(int); bool is_map_cmd(int); bool is_cmd_ni(int); char *get_command_name(void *,int);
]]
local layout=vim.json.decode(table.concat(vim.fn.readfile(vim.env.REOVIM_LAYOUT),'\n'))
assert(ffi.sizeof('exarg_T')==layout.size)
for field,value in pairs(layout) do if field~='size' and field~='align' then assert(ffi.offsetof('exarg_T',field)==value,field) end end
assert(ffi.alignof('exarg_T')==layout.align)
local rows={}
local function offset(p,b) if p==nil then return -1 end return tonumber(ffi.cast('intptr_t',p)-ffi.cast('intptr_t',b)) end
local function buf(s) return ffi.new('char[?]',#s+16,s) end
local function emit(...) rows[#rows+1]={...} end
local samples={'','x','a b','a\\ b','a\\\\b','\\','\\ ','a\\ b\\ c d','é','é\\ é z','شّ\\ a z','a|b','a\nb','a\tb',string.char(255,128,92,32,65)}
local seed=7
for i=1,1200 do local s={} for j=1,i%70 do seed=(seed*16807)%2147483647; local alphabet={'a','b',' ','\t','\\','é','é',string.char(255)};s[#s+1]=alphabet[seed%#alphabet+1] end samples[#samples+1]=table.concat(s) end
for _,s in ipairs(samples) do
 for _,remove in ipairs({false,true}) do local b=buf(s);local p=ffi.C.skip_cmd_arg(b,remove);emit('skip',s,remove,offset(p,b),ffi.string(b,#s+1)) end
 for _,f in ipairs({'find_nextcmd','check_nextcmd'}) do local b=buf(s);emit(f,s,offset(ffi.C[f](b),b)) end
end
for _,s in ipairs({'+','+cmd','+foo\\ bar next','+é\\ a next','plain','++next','+foo\tbar','+a\\\\b c'}) do local b=buf(s);local pp=ffi.new('char *[1]',b);local p=ffi.C.getargcmd(pp);local n=offset(p,b);emit('getargcmd',s,n>=0 and n<=#s and n or -2,p~=nil and ffi.string(p) or '',offset(pp[0],b),ffi.string(b,#s+1)) end
for _,word in ipairs({'binary','edit','encoding','print','k','substitute'}) do for min=1,#word do for len=0,#word do for _,tail in ipairs({'',' ','x','!','é'}) do local s=word:sub(1,len)..tail;local b=buf(s);local pp=ffi.new('char *[1]',b);emit('checkforcmd',s,word,min,ffi.C.checkforcmd(pp,word,min),offset(pp[0],b)) end end end end
for _,s in ipairs({'++bin file','++binary file','++binaryx file','++nobin file','++nobinary file','++edit file','++editx file','++p file','++px file','++ff=unix file','++ff=dos file','++ff=mac file','++ff=bad file','++ff= file','++fileformat=dos file','++enc=UTF-8 file','++encoding=LaTiN1 file','++enc=X\\ Y file','++bad=keep file','++bad=KEEP file','++bad=drop file','++bad=? file','++bad=é file','++bad= file','++foo=bar file'}) do local b=buf(s);local e=ffi.new('exarg_T');e.arg=b;e.cmd=b;e.force_bin=9;e.force_ff=7;e.force_enc=8;e.bad_char=6;local result=ffi.C.getargopt(e);emit('getargopt',s,result,offset(e.arg,b),e.force_bin,e.force_ff,e.force_enc,e.bad_char,e.read_edit,e.mkdir_p,ffi.string(b,#s+1)) end
for _,s in ipairs({'','keep','KEEP','drop','Drop','?','xx','é',string.char(255)}) do local b=buf(s);local e=ffi.new('exarg_T');e.bad_char=42;emit('bad',s,ffi.C.get_bad_opt(b,e),e.bad_char) end
vim.cmd('command! PortAlpha echo 1');vim.cmd('command! PortAlpine echo 2');vim.cmd('command! -buffer PortBeta echo 3')
local names=vim.json.decode(table.concat(vim.fn.readfile(vim.env.REOVIM_NAMES),'\n'))
for idx,name in ipairs(names) do
 local id=ffi.C.excmd_get_cmdidx(name,#name);emit('metadata',name,id,tonumber(ffi.C.excmd_get_argt(id)),ffi.C.is_loclist_cmd(id),ffi.C.is_map_cmd(id),ffi.C.is_cmd_ni(id),ffi.string(ffi.C.get_command_name(nil,idx-1)))
 for len=1,#name do local s=name:sub(1,len);local b=buf(s);local e=ffi.new('exarg_T');e.cmd=b;local full=ffi.new('int[1]');local p=ffi.C.find_ex_command(e,full);emit('lookup',s,ffi.C.excmd_get_cmdidx(s,#s),ffi.C.cmd_exists(s),offset(p,b),e.cmdidx,e.flags,full[0],vim.fn.fullcommand(s)) end
end
for _,s in ipairs({'','def','deletel','deletep','deleteX','sc','si','sr','kA','py3file','2match','3match','PortAl','PortAlpha','PortBeta','PortUnknown',':::silent','123print','1,3print','%delete','<','@','!','é'}) do local b=buf(s);local e=ffi.new('exarg_T');e.cmd=b;local full=ffi.new('int[1]');local p=ffi.C.find_ex_command(e,full);emit('extra',s,ffi.C.cmd_exists(s),offset(p,b),e.cmdidx,e.flags,e.useridx,full[0],vim.fn.fullcommand(s));emit('completion',s,vim.fn.getcompletion(s,'cmdline')) end
for _,s in ipairs({'print l#p','delete! a','put a','put =1+2','substitute!','edit ++enc=UTF-8 file','edit +foo\\ bar file','read ++edit file','write ++p file'}) do local ok,result=pcall(vim.api.nvim_parse_cmd,s,{});emit('parse',s,ok,result) end
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
