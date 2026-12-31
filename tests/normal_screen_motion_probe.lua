-- Compare visible-row motions in actual windows, including operator and Visual endpoints.
local rows = {}
local datasets = {
  plain = {'short', '   ' .. string.rep('abcdefgh ', 16), ' x', '', string.rep('abc ', 16), 'last'},
  unicode = {'wide', '\t' .. string.rep('界á 한글 ', 20), string.rep('  abc\t', 18), '', 'tail'},
}
local modes = {
  {'wrap', 'setlocal wrap nonumber'},
  {'numbers', 'setlocal wrap number numberwidth=3 | set cpo+=n'},
  {'continuation', 'setlocal wrap linebreak breakindent showbreak=>>'},
  {'smooth', 'setlocal wrap smoothscroll scrolloff=2'},
  {'nowrap', 'setlocal nowrap number sidescrolloff=1'},
  {'fold', 'setlocal wrap foldmethod=manual | 3,4fold'},
  {'conceal', 'setlocal wrap conceallevel=2 concealcursor=nv | lua vim.api.nvim_buf_set_extmark(0, vim.api.nvim_create_namespace("screen-motion"), 2, 0, {end_row=3,conceal_lines=""})'},
}
local commands = {'gj', 'gk', '4gj', '6gk', '$gj', 'g0', 'g^', 'gm', 'g$', '2g$', 'g<End>',
                  'H', 'M', 'L', '3H', '3L', 'v2gjy', 'dg$', 'dM', 'y3L', '999gk', '999gj'}
local function run(keys)
  vim.cmd.normal({args={vim.keycode(keys)},bang=true})
end
for _, data in ipairs({'plain', 'unicode'}) do
  for _, mode in ipairs(modes) do
    for _, width in ipairs({12, 29}) do
      vim.cmd('silent! only! | enew! | vsplit')
      vim.api.nvim_win_set_width(0, width)
      local text = datasets[data]
      for _, keys in ipairs(commands) do
        vim.cmd('set cpo& | setlocal nosmoothscroll nobreakindent nolinebreak showbreak= scrolloff=0 virtualedit= conceallevel=0 | setlocal foldmethod=manual | silent! normal! zE')
        vim.api.nvim_buf_clear_namespace(0,-1,0,-1)
        vim.api.nvim_buf_set_lines(0,0,-1,false,text)
        vim.fn.setreg('"','')
        vim.cmd(mode[2])
        vim.api.nvim_win_set_cursor(0,{2,0})
        run('22lzt')
        if mode[1] == 'nowrap' then run('8zl') end
        if mode[1] == 'smooth' then run('<C-e>') end
        vim.cmd('redraw!')
        run(keys)
        local v = vim.fn.winsaveview()
        rows[#rows+1] = {data, mode[1], width, keys, vim.fn.getcurpos(), v.topline,v.leftcol,
                          v.skipcol,v.topfill,v.curswant,vim.fn.getreg('"'),vim.api.nvim_buf_get_lines(0,0,-1,false)}
      end
    end
  end
end
-- On a 12-column window, gj must be able to move one screen row without changing the buffer line.
vim.cmd('setlocal wrap nonumber nolist nobreakindent nolinebreak showbreak= | set cpo&')
vim.api.nvim_win_set_width(0,12)
vim.api.nvim_buf_set_lines(0,0,-1,false,{string.rep('a',50)})
vim.api.nvim_win_set_cursor(0,{1,0})
run('gj')
assert(vim.fn.line('.') == 1 and vim.fn.col('.') == 13)
vim.fn.writefile({vim.json.encode(rows)},assert(vim.env.REOVIM_REPORT))
vim.cmd('qa!')
