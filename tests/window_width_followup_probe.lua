-- Production width/cursor contracts, including automatic fold updates.
local ffi=require('ffi')
ffi.cdef[[extern void *curwin;typedef struct {int lnum,col,coladd;} wf_pos;
void getvcol(void *,wf_pos *,int *,int *,int *);int linetabsize_eol(void *,int);int plines_win_nofold(void *,int);]]
local rows={};local calls=0
_G.WidthFollowupFold=function() calls=calls+1;return 1 end
for _,fold in ipairs({'0','2','auto:3'})do
 for _,cpo in ipairs({'','n'})do
  for _,status in ipairs({'','%l'})do
   for _,numbers in ipairs({0,1,2})do
    vim.api.nvim_buf_set_lines(0,0,-1,true,{'a❤️界é\tend',string.rep('a界 ',40),'tail'})
    vim.wo.foldenable=true;vim.wo.foldmethod='expr';vim.wo.foldexpr='v:lua.WidthFollowupFold()';vim.wo.foldcolumn=fold
    vim.o.cpoptions=cpo;vim.wo.statuscolumn=status;vim.wo.number=numbers==1;vim.wo.relativenumber=numbers==2
    vim.wo.wrap=true;vim.wo.linebreak=true;vim.wo.breakindent=true;vim.wo.showbreak='→';vim.o.columns=40
    vim.cmd('normal! zx')
    for line=1,3 do
     local w=ffi.C.curwin;local p=ffi.new('wf_pos',{line,2147483647,0});local a,b,c=ffi.new('int[1]'),ffi.new('int[1]'),ffi.new('int[1]')
     ffi.C.getvcol(w,p,a,b,c)
     rows[#rows+1]={fold,cpo,status,numbers,line,tonumber(a[0]),tonumber(b[0]),tonumber(c[0]),ffi.C.linetabsize_eol(w,line),ffi.C.plines_win_nofold(w,line)}
    end
   end
  end
 end
end
assert(calls>0)
io.stdout:write(vim.json.encode(rows));vim.cmd('qa!')
