-- Function/controller fixtures; no interactive editor or user configuration.
local rows={}
local dir=assert(vim.env.REOVIM_FIXTURE)
local function emit(...)rows[#rows+1]={...}end
local function reset()
 vim.cmd('silent! tabonly! | silent! only! | silent! %bwipeout! | enew!')
 vim.cmd('set noautowrite noautowriteall write noconfirm nogdefault report=2')
 vim.bo.swapfile=false;vim.bo.undolevels=-1
 vim.api.nvim_buf_set_lines(0,0,-1,false,{'  alpha','\tbeta','gamma','delta','epsilon'})
 vim.bo.undolevels=1000;vim.bo.modified=false
 vim.api.nvim_win_set_cursor(0,{3,0});vim.v.errmsg=''
 vim.cmd('cd '..vim.fn.fnameescape(dir))
 vim.g.port_counter=0
end
local function state()
 local wins={};for _,w in ipairs(vim.api.nvim_tabpage_list_wins(0))do wins[#wins+1]={vim.api.nvim_get_option_value('previewwindow',{win=w}),vim.api.nvim_get_option_value('winfixheight',{win=w})}end
 return {vim.api.nvim_buf_get_lines(0,0,-1,false),vim.api.nvim_win_get_cursor(0),vim.bo.modified,vim.bo.buftype,vim.bo.modifiable,vim.bo.buflisted,vim.fn.bufname('%'),vim.fn.bufname('#'),vim.fn.getcwd(),vim.v.errmsg,wins,vim.g.port_counter}
end
local function command(cmd)
 reset();local ok,result=pcall(vim.api.nvim_exec2,cmd,{output=true});emit(cmd,ok,result,state())
end
for _,cmd in ipairs({
 '1,4print','1,4number','1,4list','1,4copy 5','1,4copy 0','1,4left','1,4right 24','1,4center 24','1,4right bad',
 'z','z+','z-','z.','z=','z^','2z# 3','z bad','global/a/print','global/a/let g:port_counter+=1','vglobal/a/number','global/a/1,2copy 5',
 '1,3s/\\n//','1,3s/\\n//g','1,3s/\\n//l','1,3s/\\n//#','1,3s/\\n//p','1,3s/\\n//n',
 '1,3s/a/Z/g','1,3s/a/Z/n','s/a/Z/e','1,3s/a/Z/gi','1,3s/a/Z/gI','s/abc/Z/z','s/a/Z/2','s#alpha#x#','s a x ',
 'pwd','lcd '..dir..'/sub','tcd '..dir..'/sub','cd '..dir..'/sub','cd missing','cd '..dir..'/sub | cd -',
 'redir => g:port_capture | silent echo "capture" | redir END | echo g:port_capture',
 'redir @a | silent echo "register" | redir END | echo @a','redir @A | silent echo "append" | redir END | echo @a',
 'redir => g:port_capture | silent echo "first" | redir => g:port_other | silent echo "second" | redir END | echo g:port_other',
 'redir invalid','file renamed','0file','3file','0file wrong','set shortmess+=F | file quiet',
 'set nowrite | write! '..dir..'/output','write! '..dir..'/output','write ++p! '..dir..'/nested/output','saveas! '..dir..'/saved',
 'update '..dir..'/output','set modified | update! '..dir..'/updated',
 'args '..dir..'/one '..dir..'/two | first | argdo let g:port_counter+=1',
 'args '..dir..'/one '..dir..'/two | first | wnext!','args '..dir..'/one '..dir..'/two | last | wprevious!',
 'args '..dir..'/one '..dir..'/two | bufdo let g:port_counter+=1',
 'split | windo let g:port_counter+=1','tabnew | tabdo let g:port_counter+=1','checktime',
 'compiler no_such_compiler_port','compiler! no_such_compiler_port','compiler portfixture',
 'set autowrite | edit '..dir..'/one | set modified | next '..dir..'/two',
 'set autowriteall | edit '..dir..'/one | set modified | wall',
 'sandbox file blocked','sleep 0m','sleep -1','sleep 1x','perldo print','py3do pass','lua =1',
 'help help','help nonexistent_port_subject','help help@en','helpclose','help help | helpclose',
 'helptags '..dir..'/docs','helptags '..dir..'/bad_docs','helptags missing_port_docs'
})do command(cmd)end
-- :change reads the same supplied command-line source in each Native build.
for _,cmd in ipairs({'1,3change\nnew line\n.','set autoindent\n1,2change!\nnew line\n.','5change\nlast\n.'})do command(cmd)end
-- Direct public production heuristic, with every valid offset in mixed subjects.
local ffi=require('ffi');ffi.cdef[[int help_heuristic(char *,int,bool);]]
for _,s in ipairs({'','+','+feature','alpha-beta','한글🙂abc','a b c','12345','!!!','a\255b'})do
 local b=ffi.new('char[?]',#s+1,s)
 for i=0,#s do for _,wrong in ipairs({false,true})do emit('heuristic',s,i,wrong,ffi.C.help_heuristic(b,i,wrong))end end
end
for _,f in ipairs({'docs/tags','output','saved','updated','one','two','nested/output'})do
 local path=dir..'/'..f;emit('file',f,vim.fn.filereadable(path)==1 and vim.fn.readfile(path) or false)
end
local file=assert(io.open(vim.env.REOVIM_REPORT,'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
