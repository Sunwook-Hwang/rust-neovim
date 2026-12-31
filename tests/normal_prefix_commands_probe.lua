local rows = {}
local function normal(keys)
  vim.cmd.normal({bang=true,args={vim.keycode(keys)}})
end
local lines = {}
for i = 1, 42 do
  lines[i] = ('  line %d   alpha 界 alpha  '):format(i) .. ('abc '):rep(i % 6) .. '!'
end
local function snapshot()
  local v = vim.fn.winsaveview()
  return { vim.fn.getcurpos(), v.topline, v.leftcol, v.skipcol, vim.wo.foldenable, vim.wo.foldlevel,
           vim.fn.foldclosed(16), vim.fn.foldclosedend(16), vim.fn.getreg('"'),
           vim.api.nvim_buf_get_lines(0,0,3,false), vim.api.nvim_buf_get_lines(0,14,18,false) }
end
for _, wrap in ipairs({true,false}) do
  for _, kind in ipairs({'manual','marker'}) do
    for _, key in ipairs({
      'zt','z<CR>','z<kEnter>','z+','zz','z.','z^','zb','z-','21z^','999zt','4z<CR>',
      'zH','2zh','z<Left>','zL','3zl','z<Right>','zs','ze','z15l','z25h',
      'za','zA','zo','zO','zc','zC','zv','zx','zX','zm','3zm','zM','zr','5zr','zR',
      'zn','zN','zi','zj','zk','2zF','zfj','zd','zD','zE','vjzc','Vzo','zP','zp','vllzy','dzb','z!',
      'g<Home>','g<kHome>','g<End>','g<kEnd>','g<Up>','g<Down>','gM','1gM','99gM','500gM','g_',
      'ge','gE','g^','gm','g8','8g8','ga','g<C-G>','2go','gJ','gUiw','g?iw','g~iw',
      'gH<Esc>','gh<Esc>','g<C-H><Esc>','vllg<C-A>','vllg<C-X>','gV','gg','3gg','gX',
    }) do
      vim.cmd('enew! | set hidden | setlocal foldmethod=manual foldlevel=3 foldenable')
      vim.wo.wrap=wrap
      vim.o.sidescrolloff = 3
      vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
      if kind=='manual' then
        vim.cmd('14,20fold | 15,17fold | normal! zR')
      else
        vim.api.nvim_buf_set_lines(0,13,14,false,{'top {{{1'})
        vim.api.nvim_buf_set_lines(0,19,20,false,{'end }}}1'})
        vim.wo.foldmethod='marker'
        vim.cmd('normal! zR')
      end
      vim.api.nvim_win_set_cursor(0,{16,12})
      vim.fn.setreg('"','SAMPLE')
      vim.cmd('redraw!')
      local ok, err = pcall(normal,key)
      normal('<Esc>')
      vim.cmd('redraw!')
      rows[#rows+1]={wrap,kind,key,ok,not ok and tostring(err):match('E%d+:') or '',snapshot()}
    end
  end
end

vim.cmd('enew! | setlocal foldmethod=indent')
local ok, err = pcall(normal,'zE')
assert(not ok and tostring(err):find('E352:',1,true))
rows[#rows+1]={'fold erase error',ok}
vim.cmd('enew! | set diffopt+=foldcolumn:0')
vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
local original=vim.api.nvim_get_current_win()
vim.cmd('diffthis | vertical new')
vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
vim.api.nvim_buf_set_lines(0,20,21,false,{'change'})
vim.cmd('diffthis | diffupdate')
for _,key in ipairs({'zn','zN','zi','zi'}) do
  normal(key)
  local other=vim.api.nvim_get_option_value('foldenable',{win=original})
  assert(other==vim.wo.foldenable)
  rows[#rows+1]={'diff fold',key,other}
end
vim.cmd('diffoff! | only!')
vim.cmd('tabnew | tabnew')
for _,case in ipairs({{'1gt',1},{'gt',2},{'gT',1},{'g<Tab>',2}}) do
  normal(case[1])
  assert(vim.fn.tabpagenr()==case[2])
  rows[#rows+1]={case[1],vim.fn.tabpagenr()}
end
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
vim.cmd('qa!')
