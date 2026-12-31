local rows = {}
for _, count in ipairs({'99999999999999999999', '18446744073709551615', '10000000000000000001'}) do
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {'one', 'two', 'three', 'four'})
  vim.keymap.set('n', '<F5>', function()
    assert(vim.v.count == 999999999 and vim.v.count1 == vim.v.count)
    rows[#rows + 1] = {count, vim.v.count, vim.v.count1}
  end)
  vim.api.nvim_feedkeys(vim.keycode(count .. '<F5>'), 'mx', false)
  assert(rows[#rows][1] == count)
  for _, motion in ipairs({'G', 'gg', '|'}) do
    vim.api.nvim_win_set_cursor(0, {2, 0})
    vim.cmd.normal({args = {count .. motion}, bang = true})
    rows[#rows + 1] = {motion, vim.api.nvim_win_get_cursor(0)}
  end
end
vim.fn.writefile({vim.json.encode(rows)}, assert(vim.env.REOVIM_REPORT))
