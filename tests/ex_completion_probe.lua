-- Atomic controller contracts for the remaining Ex parser, edits and substitution.
-- Each case has fresh buffer state; commands exercise original functions, not an interactive E2E.
local rows={};local dir=assert(vim.env.REOVIM_FIXTURE)
local function emit(...)rows[#rows+1]={...}end
local function reset(lines)
 vim.cmd('silent! tabonly! | silent! only! | silent! %bwipeout! | enew!')
 vim.cmd('set noconfirm noautowrite noautowriteall write nogdefault magic startofline report=2 nohlsearch')
 vim.bo.swapfile=false;vim.bo.modifiable=true;vim.bo.undolevels=-1
 vim.api.nvim_buf_set_lines(0,0,-1,false,lines or {'alpha a','Beta b','a a','last'})
 vim.bo.undolevels=1000;vim.bo.modified=false;vim.api.nvim_win_set_cursor(0,{2,1});vim.v.errmsg=''
 vim.g.port_events={};vim.g.port_result={}
end
local function state()
 return {lines=vim.api.nvim_buf_get_lines(0,0,-1,false),cursor=vim.api.nvim_win_get_cursor(0),modified=vim.bo.modified,modifiable=vim.bo.modifiable,listed=vim.bo.buflisted,name=vim.fn.bufname('%'),alt=vim.fn.bufname('#'),errmsg=vim.v.errmsg,events=vim.g.port_events,result=vim.g.port_result,wins=#vim.api.nvim_list_wins(),tabs=#vim.api.nvim_list_tabpages()}
end
local function run(cmd,lines)
 io.stderr:write('case '..tostring(#rows+1)..' '..cmd..'\n');io.stderr:flush()
 reset(lines);local ok,result=pcall(vim.api.nvim_exec2,cmd,{output=true});emit(cmd,ok,result,state())
end
for _,mod in ipairs({'','silent ','silent! ','keepjumps ','keeppatterns ','lockmarks ','noautocmd ','sandbox ','verbose 0 ','filter /alpha/ '})do
 for _,cmd in ipairs({'1,3print','1,3s/a/X/g','1,3s/a/X/n','normal! gg$','2,4sort','1,3move 4','1,3copy 4'})do run(mod..cmd)end
end
for _,cmd in ipairs({
 '',':','#! comment','" comment','2','2|number','%','0print','99print','1,99print','3,1print','print!','delete a 2 p',
 'set nomodifiable | 1delete','sandbox edit '..dir..'/one','silent! unknown_port_command | let g:port_result=[1]',
 'normal! gg0x','normal! G$','execute "normal! gg$"','wincmd h','split | wincmd w','tabnew | tabs',
 'sort','sort!','sort i','sort u','sort n','sort b','sort x','sort o','sort f','sort /a/','sort r /a/',
 'uniq','uniq!','uniq i','uniq /a/','1,3append\nadded\n.','1,3insert\nadded\n.','1,2change\nchanged\n.','ascii',
 '1,3s/a/X/g','1,3s/a/X/n','1,3s/a/X/gn','1,3s/a/X/p','1,3s/a/X/l','1,3s/a/X/#','1,3s/a/X/I','1,3s/a/X/i',
 '1,3s/a/X/g | &','1,3s/a/X/g | &&','1,3s/a/X/g | ~','s/none/X/e','s/none/X/','s/a/X/0','s/a/X/2147483647',
 's/a/X/bad','s#alpha#X#','s\\/X/','s\\?X?','s\\&X&','s\\xXx',
 '1,3s/\\n/,/','1,3s/\\n/,/g','1,3s/a\\nb/X/g','1,3s/a/X\\rY/g','1,3s/a/\\\\/g',
 '1,3s/^/X/g','1,3s/$/X/g','1,3s/a*/X/g','1,3s/\\n\\zs/X/g',
 '1,3s/a/\\=toupper(submatch(0))/g','1,3s/a/\\=col(".")/g','1,3s/a/\\=execute("s#^##gn")/g',
 '1,3s/a/\\=does_not_exist_port()/g','set nomodifiable | 1,3s/a/X/n','set nomodifiable | 1,3s/a/X/g',
 'normal! gg$ | s/a/X/ | &','if 0\ns/a/X/g\nendif','if 0\ns/a/X/garbage\nendif',
 'let g:port_result=[]\nfor i in range(4)\ntry\nif i==2\ncontinue\nendif\ncall add(g:port_result,i)\nfinally\ncall add(g:port_result,-i)\nendtry\nendfor',
 'function! PortReturn()\ntry\nreturn 3\nfinally\nlet g:port_result=[9]\nendtry\nendfunction\ncall add(g:port_result,PortReturn())',
 'try\nexecute "unknown_port_command"\ncatch\nlet g:port_result=[v:exception]\nfinally\ncall add(g:port_result,"finally")\nendtry',
 'command! -nargs=* PortUser let g:port_result=[<q-args>] | PortUser a b',
 'command! PortAmbiguousOne echo 1 | command! PortAmbiguousOther echo 2 | PortAmbiguous',
 'read '..dir..'/one','read! printf shell_line','1,2!cat','silent !true',
 'edit '..dir..'/one','edit +2 '..dir..'/one','edit ++ff=unix '..dir..'/one','split '..dir..'/one','vsplit '..dir..'/one',
 'edit '..dir..'/one | edit '..dir..'/two','edit '..dir..'/one | edit','edit '..dir..'/one | set modified | edit '..dir..'/two',
 'edit '..dir..'/one | set modified | edit! '..dir..'/two','badd '..dir..'/one','balt '..dir..'/one',
 -- Restart is omitted from dynamic cases; its host ABI and source are audited.
  'detach!','connect','nogui','lsp does-not-exist',
})do run(cmd)end
-- Unicode, zero-width and multiline replacement combinations exercise owned text assembly.
for _,lines in ipairs({{'é é é','🙂 é','last'},{'a','b','c'},{'a a','a a','a a'},{'','a',''}})do
 for _,pattern in ipairs({'a','é','^','$','\\n','a\\nb','a*'})do
  for _,replacement in ipairs({'Z','X\\rY','\\=toupper(submatch(0))'})do
   run('%s/'..pattern..'/'..replacement..'/ge',lines)
  end
 end
end
-- Reentrant BufLeave/BufRead callbacks may redirect or delete buffers/windows.
local group=vim.api.nvim_create_augroup('PortFileEdit', {clear=true})
for _,case in ipairs({
 {'BufLeave','let g:port_events+= ["leave"]'},
 {'BufReadPost','let g:port_events+= ["read"] | normal! G$'},
 {'BufEnter','let g:port_events+= ["enter"]'},
 {'BufReadPost','throw "port-read-error"'},
 {'BufLeave','throw "port-leave-error"'},
 {'BufReadPost','setlocal nomodifiable'},
 {'BufReadPost','bwipeout!'},
})do
 vim.api.nvim_clear_autocmds({group=group});reset()
 vim.cmd('edit '..dir..'/one');vim.api.nvim_create_autocmd(case[1],{group=group,pattern='*',command=case[2]})
 local ok,result=pcall(vim.api.nvim_exec2,'edit '..dir..'/two',{output=true})
 vim.api.nvim_clear_autocmds({group=group});emit('reentry',case,ok,result,state())
end
vim.api.nvim_del_augroup_by_id(group)
local f=assert(io.open(vim.env.REOVIM_REPORT,'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
