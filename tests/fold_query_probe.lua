-- Function contracts on actual Native windows; no terminal redraw or timing probe.
local ffi=require('ffi')
ffi.cdef[[typedef struct{int32_t lnum;int col,coladd;} FoldPos;typedef struct{int32_t line;int level,low;int32_t lines;} FoldInfo;extern void *curwin;bool hasFoldingWin(void*,int32_t,int32_t*,int32_t*,bool,FoldInfo*);FoldInfo fold_info(void*,int32_t);int getDeepestNesting(void*);void foldAdjustCursor(void*);void openFold(FoldPos,int);void closeFold(FoldPos,int);void openFoldRecurse(FoldPos);void closeFoldRecurse(FoldPos);void foldOpenCursor(void);void newFoldLevel(void);void foldCheckClose(void);void opFoldRange(FoldPos,FoldPos,int,int,bool);void foldCreate(void*,FoldPos,FoldPos);void deleteFold(void*,int32_t,int32_t,int,bool);int foldMoveTo(bool,int,int);void foldUpdate(void*,int32_t,int32_t);void foldUpdateAll(void*);void foldUpdateAfterInsert(void);int foldManualAllowed(bool);]]
local rows={}
local function collect(method,phase)
 local win=ffi.C.curwin
 rows[#rows+1]={method,phase,'depth',ffi.C.getDeepestNesting(win)}
 rows[#rows+1]={method,phase,'buffer',vim.api.nvim_buf_get_lines(0,0,-1,false)}
 for line=1,48 do
  local first,last=ffi.new('int32_t[1]',-77),ffi.new('int32_t[1]',-88)
  local info=ffi.new('FoldInfo[1]');info[0].line=-99;info[0].level=-100;info[0].low=-101;info[0].lines=-102
  local folded=ffi.C.hasFoldingWin(win,line,first,last,true,info)
  local uncached=ffi.C.fold_info(win,line)
  rows[#rows+1]={method,phase,line,folded,tonumber(first[0]),tonumber(last[0]),tonumber(info[0].level),info[0].level~=0 and tonumber(info[0].line)or 0,info[0].level~=0 and tonumber(info[0].low)or 0,tonumber(uncached.level),tonumber(uncached.lines),uncached.level~=0 and tonumber(uncached.line)or 0,uncached.level~=0 and tonumber(uncached.low)or 0,vim.fn.foldlevel(line)}
 end
end
for _,method in ipairs({'manual','indent','expr','marker','syntax','diff'})do
 vim.cmd('only!');vim.cmd('enew!');vim.o.foldclose='';vim.wo.foldmethod='manual'
 local lines={}
 for i=1,48 do lines[i]=(i%12>=3 and i%12<=9 and '    'or '')..'line '..i end
 lines[2]='BEGIN {{{';lines[19]='END }}}';lines[25]='BEGIN {{{';lines[43]='END }}}'
 vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
 vim.wo.foldenable=true;vim.wo.foldminlines=0;vim.wo.foldlevel=1;vim.wo.foldnestmax=20
 if method=='manual' then
  for _,range in ipairs({'2,19fold','4,11fold','6,9fold','25,43fold','28,36fold'})do vim.cmd(range)end
 elseif method=='expr' then vim.wo.foldexpr="v:lnum % 12 == 2 ? '>1' : (v:lnum % 12 == 10 ? '<1' : 1)"
 elseif method=='syntax' then vim.cmd('syntax clear');vim.cmd('syntax region FoldTest start=/BEGIN/ end=/END/ fold')
 elseif method=='diff' then
  vim.cmd('vnew');local other=vim.api.nvim_get_current_win();local otherlines=vim.deepcopy(lines);otherlines[8]='different';otherlines[29]='also different';vim.api.nvim_buf_set_lines(0,0,-1,false,otherlines);vim.cmd('diffthis');vim.cmd('wincmd p');vim.cmd('diffthis');vim.wo.scrollbind=true;vim.cmd('diffupdate')
 end
 vim.wo.foldmethod=method
 vim.v.errmsg='';local allowed_create=ffi.C.foldManualAllowed(true);local create_error=vim.v.errmsg
 vim.v.errmsg='';local allowed_delete=ffi.C.foldManualAllowed(false);rows[#rows+1]={method,'manual-allowed',allowed_create,create_error,allowed_delete,vim.v.errmsg}
 collect(method,'initial')
 local pos=ffi.new('FoldPos',{8,0,0})
 ffi.C.openFold(pos,3);collect(method,'open')
 ffi.C.closeFold(pos,2);collect(method,'close')
 ffi.C.openFoldRecurse(pos);collect(method,'open-recursive')
 ffi.C.closeFoldRecurse(pos);collect(method,'close-recursive')
 vim.api.nvim_win_set_cursor(0,{8,0});ffi.C.foldOpenCursor();collect(method,'cursor-open')
 vim.wo.foldlevel=0;ffi.C.newFoldLevel();collect(method,'level-reset')
 vim.o.foldclose='all';ffi.C.foldCheckClose();collect(method,'automatic-close')
 ffi.C.opFoldRange(ffi.new('FoldPos',{1,0,0}),ffi.new('FoldPos',{48,0,0}),1,1,false);collect(method,'range-open')
 if method=='manual'or method=='marker'then
  ffi.C.foldCreate(ffi.C.curwin,ffi.new('FoldPos',{15,1,2}),ffi.new('FoldPos',{6,3,4}));collect(method,'create')
  ffi.C.deleteFold(ffi.C.curwin,6,15,method=='marker'and 1 or 0,true);collect(method,'delete')
 end
 vim.api.nvim_win_set_cursor(0,{1,0})
 rows[#rows+1]={method,'move-next',ffi.C.foldMoveTo(true,1,2),vim.api.nvim_win_get_cursor(0)}
 rows[#rows+1]={method,'move-end',ffi.C.foldMoveTo(false,1,2),vim.api.nvim_win_get_cursor(0)}
 rows[#rows+1]={method,'move-previous',ffi.C.foldMoveTo(true,-1,2),vim.api.nvim_win_get_cursor(0)}
 vim.cmd('5,9move 30');collect(method,'move-lines')
 ffi.C.foldUpdate(ffi.C.curwin,19,10);ffi.C.foldUpdateAll(ffi.C.curwin);ffi.C.foldUpdateAfterInsert();collect(method,'update')
 ffi.C.foldAdjustCursor(ffi.C.curwin);rows[#rows+1]={method,'cursor',vim.api.nvim_win_get_cursor(0)}
 vim.cmd('diffoff!');vim.o.foldclose=''
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
