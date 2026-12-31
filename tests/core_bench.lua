-- Controlled core workloads; these do not measure interactive rendering latency.
local count = 100000
local lines = {}
for i = 1, count do
  lines[i] = ('local value = %d -- 한글🙂 search_target'):format(i)
end
vim.o.swapfile = false
local buf = vim.api.nvim_create_buf(true, false)
vim.api.nvim_set_current_buf(buf)
local workloads = {
  buffer_load_ms = function()
    vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
    assert(vim.api.nvim_buf_line_count(buf) == count)
  end,
  buffer_edit_ms = function()
    for i = 1, 2000 do
      local row = (i * 7919) % count
      vim.cmd('let &ul = &ul') -- model separate edits with separate undo blocks
      vim.api.nvim_buf_set_text(buf, row, 6, row, 10, { 'rust' })
    end
    assert(vim.api.nvim_buf_line_count(buf) == count)
  end,
  regex_search_ms = function()
    for _ = 1, 20 do
      local result = vim.fn.searchcount({ pattern = 'search_target', maxcount = 0, timeout = 0 })
      assert(result.total == count)
    end
  end,
  unicode_width_ms = function()
    local text = ('a한글🙂é'):rep(2000)
    local width = vim.fn.strdisplaywidth(text)
    assert(width > 0)
    for _ = 1, 100 do
      assert(vim.fn.strdisplaywidth(text) == width)
    end
  end,
}
local names = { 'buffer_load_ms', 'buffer_edit_ms', 'regex_search_ms', 'unicode_width_ms' }
local selected = vim.env.REOVIM_WORKLOAD
local repeats = tonumber(vim.env.REOVIM_REPEATS) or 1
local report = {}
-- Prepare the buffer outside timing when sampling an individual workload.
if selected and selected ~= 'buffer_load_ms' then workloads.buffer_load_ms() end
for _, name in ipairs(names) do
  if not selected or selected == name then
    local start = vim.uv.hrtime()
    for _ = 1, repeats do workloads[name]() end
    report[name] = (vim.uv.hrtime() - start) / 1e6 / repeats
  end
end
vim.fn.writefile({ vim.json.encode(report) }, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
