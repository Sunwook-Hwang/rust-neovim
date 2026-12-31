-- Compare rendered cells where margin/virtual text can overwrite a wide glyph.
local root=vim.fs.dirname(vim.fs.dirname(debug.getinfo(1,'S').source:sub(2)))
local binary=assert(os.getenv('NVIM_PRG'))
local build=vim.fs.dirname(vim.fs.dirname(binary))
package.path=root..'/upstream/neovim/?.lua;'..build..'/?.lua;'..root..'/build/reovim/?.lua;'..package.path
local n=require('test.functional.testnvim')()
n.clear()
n.api.nvim_ui_attach(40,12,{rgb=true,ext_linegrid=true})
local report=n.exec_lua([[
  vim.o.swapfile=false;vim.o.laststatus=0;vim.o.showtabline=0
  vim.o.number=true;vim.o.signcolumn='yes:1';vim.o.foldcolumn='1'
  vim.o.foldmethod='manual';vim.o.showbreak='> ';vim.o.tabstop=4
  local ns=vim.api.nvim_create_namespace('character-probe')
  local report={}
  local texts={'A','ABC','Á','A한','한글','🙂','é','\tA','A\t','🇰🇷','👩‍💻',string.char(0xff)..'A',string.char(0x80)..'A',string.char(0xc2)..'A',string.char(0xc0)..'A'}
  for _,text in ipairs(texts) do
    for _,mode in ipairs({'overlay','inline','eol'}) do
      for _,column in ipairs({0,37,39}) do
        vim.api.nvim_buf_clear_namespace(0,ns,0,-1)
        vim.api.nvim_buf_set_lines(0,0,-1,false,{'🙂 '..('x'):rep(60),'abc','def','ghi'})
        local opts={virt_text={{text,'ErrorMsg'}},virt_text_pos=mode}
        if mode=='overlay' then opts.virt_text_win_col=column end
        vim.api.nvim_buf_set_extmark(0,ns,0,math.min(column,4),opts)
        vim.api.nvim_win_set_cursor(0,{1,0});vim.cmd('redraw!')
        local rows={}
        for r=1,12 do
          local cells={}
          for c=1,40 do cells[#cells+1]={vim.fn.screenstring(r,c),vim.fn.screenattr(r,c)} end
          rows[#rows+1]=cells
        end
        report[#report+1]=rows
      end
    end
  end
  local events={}
  vim.ui_attach(ns,{ext_messages=true},function(event,...)
    if event=='msg_show' then events[#events+1]={event,...} end
    return true
  end)
  vim.api.nvim_echo({{'message callback','Normal'}},false,{})
  vim.cmd('echomsg "history callback"')
  vim.wait(100,function() return #events>=2 end,1)
  assert(#events>=2,'Expected registered message callbacks')
  vim.ui_detach(ns)
  report[#report+1]=events
  return report
]])
n.get_session():close()
local file=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'))
file:write(vim.json.encode(report));file:close();os.exit(0)
