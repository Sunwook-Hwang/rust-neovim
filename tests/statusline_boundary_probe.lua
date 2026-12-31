-- Production status builder contracts; no attached UI or editor event loop.
local formats={'', 'literal', '한글 é 🙂', '%f %=%l:%c', '%<%f %=%P', '%10l:%-4c', '%#RviStatusA#abc%*%=%#RviStatusB#界', '%1*one%2*two%*', '%(group %l%)', '%{1+2}', '%{%"wide 界"%}', '%s %l', '%C%s%=%l', '%@RviClick@abc%X', '%05l %2.1b %2.1B', '%3.2{123456}%=%V', '%{g:actual_curbuf . ":" . g:actual_curwin}', '%!g:statusline_winid', '%{v:lnum . ":" . v:relnum . ":" . v:virtnum}', '%k %o %O %q %t'}
vim.api.nvim_buf_set_lines(0,0,-1,false,{'한글 é 🙂 abc','second line','last'})
vim.api.nvim_buf_set_name(0,'/tmp/reovim-status-boundary.txt')
vim.api.nvim_set_hl(0,'RviStatusA',{fg=0x123456,bg=0x345678,bold=true})
vim.api.nvim_set_hl(0,'RviStatusB',{fg=0xabcdef,italic=true})
vim.fn.sign_define('RviStatusSign',{text='界',texthl='RviStatusA'})
vim.fn.sign_place(1,'RviStatusGroup','RviStatusSign',vim.api.nvim_get_current_buf(),{lnum=1})
local records={}
for _,position in ipairs({{1,0},{1,7},{3,2}}) do
  vim.api.nvim_win_set_cursor(0,position)
  for _,format in ipairs(formats) do
    for _,width in ipairs({0,1,2,7,20,80}) do
      for _,fill in ipairs({' ','-','界','é'}) do
        for _,column in ipairs({false,true}) do
          local options={maxwidth=width,fillchar=fill,highlights=true}
          if column then options.use_statuscol_lnum=1 end
          local ok,result=pcall(vim.api.nvim_eval_statusline,format,options)
          records[#records+1]={format,width,fill,column,ok,result}
        end
      end
    end
  end
end
for _,kind in ipairs({'nofile','nowrite','acwrite','quickfix'}) do
  vim.bo.buftype=kind
  for _,width in ipairs({1,7,80}) do
    local ok,result=pcall(vim.api.nvim_eval_statusline,'%f %F %q',{maxwidth=width,highlights=true})
    records[#records+1]={'special buffer',kind,width,ok,result}
  end
end
vim.bo.buftype=''
for _,input in ipairs({0,1}) do
  vim.bo.iminsert=input
  for _,name in ipairs({'', '한글 é keymap'}) do
    vim.b.keymap_name=name
    for _,fileformat in ipairs({'unix','dos'}) do
      vim.bo.fileformat=fileformat
      for _,width in ipairs({0,1,7,80}) do
        local format='%k %o %O %q %t'
        local ok,result=pcall(vim.api.nvim_eval_statusline,format,{maxwidth=width,highlights=true})
        records[#records+1]={'keymap-offset',input,name,fileformat,ok,result}
      end
    end
  end
end
assert(vim.fn.exists('g:actual_curbuf')==0 and vim.fn.exists('g:actual_curwin')==0 and vim.fn.exists('g:statusline_winid')==0, 'status expression globals leaked')
local out=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));out:write(vim.json.encode(records));out:close()
vim.cmd('qa!')
