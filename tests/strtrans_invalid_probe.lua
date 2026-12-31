-- Compare production invalid-byte translation under mutable chartab/display options.
local report = {}
vim.o.swapfile = false
for _, display in ipairs({'lastline', 'lastline,uhex'}) do
  vim.o.display = display
  for _, isprint in ipairs({'@,161-255', '32-126'}) do
    vim.o.isprint = isprint
    for byte = 1, 255 do
      for _, prefix in ipairs({'', 'A', '한글🙂é'}) do
        local input = prefix .. string.char(byte) .. 'A'
        report[#report + 1] = {display, isprint, byte, prefix, vim.fn.strtrans(input)}
      end
    end
  end
end
local file = assert(io.open(assert(os.getenv('REOVIM_REPORT')), 'w'))
file:write(vim.json.encode(report)); file:close()
vim.cmd('qa!')
