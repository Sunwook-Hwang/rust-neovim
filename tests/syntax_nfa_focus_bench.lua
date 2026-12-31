-- Call actual production executor with a compiled pattern; compilation excluded.
local ffi=require('ffi')
ffi.cdef[[
typedef struct {int lnum; int col;} FocusPos;
typedef struct {void *prog; char *startp[10]; char *endp[10]; int col; bool ic;} FocusSingle;
typedef struct {void *prog; FocusPos startpos[10]; FocusPos endpos[10]; int col; int ic; int maxcol;} FocusMulti;
void *vim_regcomp(const char *,int);
void vim_regfree(void *);
bool vim_regexec(FocusSingle *,const char *,int);
int vim_regexec_multi(FocusMulti *,void *,void *,int,int,void *,int *);
extern void *curwin; extern void *curbuf;
]]
vim.o.regexpengine=2;vim.o.swapfile=false
local cases={
 {'sync_miss',[=[^\%(def\|class\|async\s\+def\)\s\+\h\w*\s*[(:]]=],'value_600 = 600'},
 {'matrix_miss',[=[\%(\w\|[])]\)\s*@]=],'value_600 = 600'},
 {'string_miss',[=[[uU]\=\z('''\|"""\)]=],'value_600 = 600'},
 {'number_hit',[=[\<\%([1-9]\d*\%(_\d\+\)*\|0\+\%(_0\+\)*\)\>]=],'value_600 = 600'},
 {'capture',[=[\(value\)_\(\d\+\)]=],'value_600 = 600'},
 {'backref',[=[\(ab\)\1]=],'xxababyy'},
 {'lookaround',[=[a\@<=b]=],'aab'},
 {'empty_list',[=[^z]=],'abc'},
 {'unicode_miss',[=[\%(\w\|[])]\)\s*@]=],'value = '..string.rep('한글🙂é ',20)},
 {'unicode_capture',[=[\(한글\)\(🙂\)]=],'value = '..string.rep('한글🙂é ',20)},
 {'combining',[=[é\+]=],'xxéé'},
 {'multiline',[=[a\nb]=],'a\nb'},
}
local report={};local iterations=tonumber(vim.env.FOCUS_ITERATIONS)or 10000
for _,case in ipairs(cases)do
 for _,mode in ipairs({'single','multi'})do
  -- Syntax external captures require syntax compilation context; skip unsupported \z here.
  if not case[2]:find('\\z',1,true)then
   local text=case[3];local lines=vim.split(text,'\n',{plain=true});vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
   local m=ffi.new(mode=='single'and'FocusSingle[1]'or'FocusMulti[1]');m[0].prog=ffi.C.vim_regcomp(case[2],mode=='single'and 3 or 1);assert(m[0].prog~=nil,case[1])
   local function run()if mode=='single'then return ffi.C.vim_regexec(m,text,0)and 1 or 0 else return ffi.C.vim_regexec_multi(m,ffi.C.curwin,ffi.C.curbuf,1,0,nil,nil)end end
   local expected=run();local checksum=0;local start=vim.uv.hrtime()
   for _=1,iterations do checksum=checksum+run()end
   local elapsed=vim.uv.hrtime()-start
   local signature=mode=='single'and tostring(m[0].startp[0]~=nil)or tostring(m[0].startpos[0].lnum)..':'..tostring(m[0].startpos[0].col)..':'..tostring(m[0].endpos[0].lnum)..':'..tostring(m[0].endpos[0].col)
   assert(checksum==expected*iterations)
   report[#report+1]={case=case[1],mode=mode,ns=elapsed/iterations,result=expected,checksum=checksum,signature=signature}
   ffi.C.vim_regfree(m[0].prog)
  end
 end
end
vim.fn.writefile({vim.json.encode(report)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
