local start = vim.uv.hrtime()
vim.cmd([[
  let g:reovim_dict = {}
  for i in range(1, 100000)
    let g:reovim_dict['key_' . i] = i
  endfor
  let g:reovim_sum = 0
  for pass in range(1, 5)
    for i in range(1, 100000)
      let g:reovim_sum += g:reovim_dict['key_' . i]
    endfor
  endfor
]])
assert(vim.g.reovim_sum == 25000250000)
vim.fn.writefile({ tostring((vim.uv.hrtime() - start) / 1e6) }, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
