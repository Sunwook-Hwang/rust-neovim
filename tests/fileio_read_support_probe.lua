local ffi=require('ffi')
ffi.cdef[[int set_rw_fname(const char *,const char *);]]
local C,rows=ffi.C,{}
vim.o.hidden=true
for _,listed in ipairs({true,false}) do
 for _,filetyped in ipairs({true,false}) do
  vim.cmd('enew!');vim.bo.buflisted=listed
  if filetyped then vim.bo.filetype='text' end
  local group=vim.api.nvim_create_augroup('FileReadTest',{clear=true})
  local events={}
  for _,event in ipairs({'BufDelete','BufWipeout','BufNew','BufAdd'}) do
   vim.api.nvim_create_autocmd(event,{group=group,callback=function(ev) events[#events+1]=ev.event end})
  end
  local name='named-'..tostring(listed)..tostring(filetyped)
  local ret=C.set_rw_fname(name,name)
  rows[#rows+1]={'name',listed,filetyped,ret,vim.fn.bufname(),vim.bo.filetype,events}
  vim.api.nvim_del_augroup_by_id(group)
 end
end
vim.cmd([[
function! ProbeReadConvert()
  let g:conversions += 1
  if g:convert_mode ==# 'fail'
    return 'failed'
  elseif g:convert_mode ==# 'empty'
    return ''
  endif
  call writefile(['converted ' .. v:charconvert_from .. ' to ' .. v:charconvert_to], v:fname_out)
  return ''
endfunction
]])
vim.o.charconvert='ProbeReadConvert()'
local hex=function(s) return (s:gsub('.',function(c)return ('%02x'):format(c:byte())end)) end
for _,mode in ipairs({'work','fail','empty'}) do
 vim.g.conversions=0;vim.g.convert_mode=mode
 local f=assert(io.open('encoding-in','wb'));f:write('\255\254unchanged\n');f:close()
 local ok,err=pcall(vim.cmd,'silent edit! ++enc=not-an-encoding encoding-in')
 rows[#rows+1]={'convert',mode,ok,tostring(err):match('E%d+') or '',vim.g.conversions,
                hex(vim.api.nvim_get_current_line()),vim.bo.fileencoding}
end
vim.o.autoread=true
for _,win in ipairs({1,2}) do
 vim.fn.writefile({'orig','other'},'reload'..win)
 vim.cmd('edit! reload'..win)
 vim.bo.undofile=false
 if win==2 then vim.cmd('split') end
 vim.fn.writefile({'updated','other','line three'},'reload'..win)
 vim.cmd('checktime')
 rows[#rows+1]={'reload',win,vim.api.nvim_buf_get_lines(0,0,-1,false),vim.bo.modified}
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
