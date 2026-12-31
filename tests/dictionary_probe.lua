-- Exercise Rust lookup while C still owns growth, shrinkage and key lifetimes.
vim.cmd([[
  let g:reovim_probe_dict = {}
  for i in range(1, 4000)
    let g:reovim_probe_dict['key_' . i] = i
  endfor
  for i in range(1, 3999, 2)
    call assert_equal(i, remove(g:reovim_probe_dict, 'key_' . i))
  endfor
  for i in range(1, 3999, 2)
    call assert_false(has_key(g:reovim_probe_dict, 'key_' . i))
    let g:reovim_probe_dict['key_' . i] = -i
  endfor
  for i in range(1, 4000)
    call assert_equal(i % 2 ? -i : i, g:reovim_probe_dict['key_' . i])
  endfor
  let g:reovim_probe_dict[''] = 0
  let g:reovim_probe_dict['한글🙂'] = 7
  let g:reovim_probe_dict['a'] = 8
  let g:reovim_probe_dict['ab'] = 9
  let g:reovim_probe_dict['abc'] = 10
  let g:reovim_probe_dict['Az'] = 11
  let g:reovim_probe_dict['B' . nr2char(21)] = 12
  call assert_equal(12, g:reovim_probe_dict['B' . nr2char(21)])
  call remove(g:reovim_probe_dict, 'Az')
  call assert_equal(12, g:reovim_probe_dict['B' . nr2char(21)])
  call assert_equal(7, g:reovim_probe_dict['한글🙂'])
  call assert_equal(9, g:reovim_probe_dict['ab'])
  let g:reovim_probe_copy = deepcopy(g:reovim_probe_dict)
  call assert_equal(g:reovim_probe_dict, g:reovim_probe_copy)
  call map(g:reovim_probe_dict, 'v:val + 1')
  call filter(g:reovim_probe_dict, 'v:val > 3990')
  call assert_equal(6, len(g:reovim_probe_dict))
  call assert_equal(4001, g:reovim_probe_dict.key_4000)
  call extend(g:reovim_probe_dict, {'key_4000': 5}, 'keep')
  call assert_equal(4001, g:reovim_probe_dict.key_4000)
  call extend(g:reovim_probe_dict, {'key_4000': 5}, 'force')
  call assert_equal(5, g:reovim_probe_dict.key_4000)
  call filter(g:reovim_probe_dict, '0')
  call assert_equal({}, g:reovim_probe_dict)
  let g:reovim_probe_dict.after_shrink = 42
  call assert_equal(42, g:reovim_probe_dict.after_shrink)
]])
assert(#vim.v.errors == 0, table.concat(vim.v.errors, '\n'))
assert(vim.v.errmsg == '', vim.v.errmsg)
vim.fn.writefile({ vim.json.encode({
  final = vim.g.reovim_probe_dict,
  copied_count = vim.fn.len(vim.g.reovim_probe_copy),
}) }, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
