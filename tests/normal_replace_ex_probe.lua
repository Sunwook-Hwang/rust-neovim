-- Repeat mutations, inspect which range : received, and edit counts after z.
local records = {}
local function key(s) return vim.keycode(s) end
local function normal(s) vim.cmd.normal({args={key(s)},bang=true}) end
local function fresh()
  vim.cmd('silent! only! | enew! | setlocal noexpandtab | set nosmarttab virtualedit= whichwrap&')
  vim.api.nvim_buf_set_lines(0,0,-1,false,{'before ABC','a界é\tz', 'after xyz', 'omega'})
  vim.api.nvim_win_set_cursor(0,{2,0})
  vim.v.errmsg=''
end
for _,opts in ipairs({'setlocal noexpandtab','setlocal expandtab','set smarttab virtualedit=all'}) do
  for _,k in ipairs({'r界','2rX','2ré','9rX','r<C-v>065','r<C-v>u754c',
                      'r<Tab>','r<C-v><Tab>', '3r<CR>','r<C-e>','2r<C-y>',
                      '$3lrZ','3lrZ','vlr界','vlr<C-v><CR>', 'vlr<C-v><NL>', '2rXj0.'}) do
    fresh()
    vim.cmd(opts)
    normal(k)
    records[#records+1]={opts,k,vim.api.nvim_buf_get_lines(0,0,-1,false),vim.fn.getcurpos(),
                         vim.fn.getpos("'["),vim.fn.getpos("']"),vim.fn.getreg('.'),vim.v.errmsg}
  end
end
fresh()
vim.cmd('command! -range RecordRange let g:last_range = [<line1>, <line2>]')
local function record_range(keys, expected)
  vim.g.last_range={}
  normal(keys)
  assert(vim.deep_equal(vim.g.last_range,expected),vim.inspect({keys,vim.g.last_range}))
  records[#records+1]={keys,vim.g.last_range}
end
record_range(':RecordRange<CR>',{2,2})
record_range('2:RecordRange<CR>',{2,3})
record_range('Vj:RecordRange<CR>',{2,3})
vim.g.last_range={}
vim.keymap.set('n','<F3>','<Cmd>RecordRange<CR>')
vim.api.nvim_feedkeys(key('<F3>'),'mx',false)
assert(vim.deep_equal(vim.g.last_range,{2,2}),vim.inspect(vim.g.last_range))
vim.keymap.set('n','<F4>',function() vim.g.lua_colon_count=vim.v.count end)
vim.api.nvim_feedkeys(key('3<F4>'),'mx',false)
assert(vim.g.lua_colon_count==3)
records[#records+1]={'mapping',vim.g.last_range,vim.g.lua_colon_count}
for _,k in ipairs({'z12l','2z3l','z12<Del>0l','z4<Right>','z5h','z99999999999l','z24x','dz2l','z8<CR>'}) do
  fresh()
  vim.cmd('split | setlocal nowrap')
  vim.api.nvim_buf_set_lines(0,0,-1,false,{string.rep('a',220)})
  normal(k)
  local v=vim.fn.winsaveview()
  records[#records+1]={k,v.leftcol,v.col,vim.api.nvim_win_get_height(0),vim.v.errmsg}
end
for _,k in ipairs({'ZZ','ZQ'}) do
  fresh()
  vim.cmd('new')
  local file=assert(vim.env.REOVIM_REPORT)..'.edit'
  vim.fn.writefile({'before'},file)
  vim.cmd.edit(vim.fn.fnameescape(file))
  vim.api.nvim_buf_set_lines(0,0,-1,false,{'after'})
  normal(k)
  local saved=vim.fn.readfile(file)
  assert(vim.api.nvim_tabpage_list_wins(0)[2]==nil and saved[1]==(k=='ZZ' and 'after' or 'before'))
  records[#records+1]={k,saved}
end
vim.fn.writefile({vim.json.encode(records)},assert(vim.env.REOVIM_REPORT))
vim.cmd('qa!')
