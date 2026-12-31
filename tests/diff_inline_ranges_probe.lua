-- Observe per-byte highlights before and after changing the text and the inline algorithm.
local api,rows=vim.api,{}
local wins,bufs={},{}
local texts={
  {'unchanged','word.one LONG replacement','á Σ énd!', ' spaced   line','abcABCxyz','漢字:  ending','new tail'},
  {'unchanged','word.two SMALL alteration','à σ end!', 'spaced line ', 'abcD xyz','漢字。ending','extra','tail'},
  {'unchanged','word.one SHORT replacement','á ς end!', ' SPACED line','ABCxyz','字 ending','tail'},
}
for i=1,#texts do
  if i>1 then vim.cmd.vnew() end
  wins[i]=api.nvim_get_current_win();bufs[i]=api.nvim_get_current_buf()
  api.nvim_buf_set_lines(0,0,-1,false,texts[i]);vim.cmd.diffthis()
end
for _,inline in ipairs({'none','simple','char','word'}) do
  for _,options in ipairs({'',',icase',',iwhite',',iwhiteall'}) do
    vim.o.diffopt='internal,filler,inline:'..inline..options
    for pass=1,2 do
      api.nvim_buf_set_lines(bufs[1],1,2,false,{pass==1 and texts[1][2] or 'word.two LONG! REPLACEMENT'})
      vim.cmd.diffupdate()
      for i,win in ipairs(wins) do
        api.nvim_win_call(win,function()
          for line,value in ipairs(api.nvim_buf_get_lines(0,0,-1,false)) do
            local hl={}
            for col=1,#value+1 do hl[col]=vim.fn.synIDattr(vim.fn.diff_hlID(line,col),'name') end
            rows[#rows+1]={inline,options,pass,i,line,hl}
          end
        end)
      end
    end
  end
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
