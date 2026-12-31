-- Use actual UI input so mode changes, additional keys and command completion run in the main loop.
local root = vim.fs.dirname(vim.fs.dirname(debug.getinfo(1, 'S').source:sub(2)))
local build = vim.fs.dirname(vim.fs.dirname(assert(os.getenv('NVIM_PRG'))))
package.path = root .. '/upstream/neovim/?.lua;' .. build .. '/?.lua;' .. package.path
local n = require('test.functional.testnvim')()
local rows = {}
n.clear({merge=false,args={'--embed','--headless','-u','NONE','-i','NONE','-n'}})
n.api.nvim_ui_attach(50, 12, {rgb=true,ext_linegrid=true})
n.exec_lua([[
  vim.cmd('set showmode showcmd timeoutlen=50 ttimeoutlen=20 noswapfile')
  vim.cmd('lnoremap x X')
  vim.cmd('nnoremap <F3> 2dw')
]])
for _, scenario in ipairs({
  {'', '3d2w'}, {'', '"ayy'}, {'', '<F3>'}, {'', 'v2lcQ<Esc>'},
  {'', 'ghZ<Esc>'}, {'', 'iabc<C-O>0D<Esc>'}, {'', 'v<C-G><C-O>l<Esc>'},
  {'', 'ma2jg`a'}, {'','2f界'}, {'','r界'}, {'','ré'}, {'','gri'},
  {'', 'r<C-K>a:'}, {'setlocal cpoptions+=D','r<C-K>a:'},
  {'setlocal iminsert=1','rx'}, {'setlocal iminsert=1','fx'},
  {'', 'f<C-\\><C-N>'}, {'','g<C-\\><C-G>'}, {'', 'f<Esc>'}, {'', 'g<Esc>'},
  {'setlocal rightleft', '2l'}, {'set keymodel=startsel,stopsel','<S-Right><Right>'},
  {'', 'qa2lq@a'}, {'', 'z2<CR>'}, {'', 'g?iw'},
}) do
  n.exec_lua([[
    vim.cmd('enew! | set keymodel= cpoptions& | setlocal iminsert=0 norightleft')
    vim.api.nvim_buf_set_lines(0,0,-1,false,{'alpha beta gamma delta epsilon zeta seven','界 abc 界','third'})
    vim.api.nvim_win_set_cursor(0,{1,0})
    vim.fn.setreg('a','')
    vim.fn.setreg('"','')
    vim.v.errmsg=''
    if ... ~= '' then vim.cmd(...) end
  ]],scenario[1])
  n.feed(scenario[2] .. '<Esc>')
  n.poke_eventloop()
  rows[#rows+1]={scenario,n.exec_lua([[
    return {vim.fn.mode(1),vim.fn.getcurpos(),vim.fn.getreg('"'),vim.fn.getreg('a'),
      vim.api.nvim_buf_get_lines(0,0,-1,false),vim.v.errmsg,vim.v.register}
  ]])}
  n.feed('<Esc><Esc>')
  n.poke_eventloop()
end
local out=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'))
out:write(vim.json.encode(rows))
out:close()
os.exit(0)
