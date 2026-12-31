local directory = assert(os.getenv('REOVIM_FIXTURE'))
local rows = {}
vim.o.swapfile = false
vim.o.shadafile = 'NONE'
vim.o.sessionoptions = 'globals'
local names = {'UPPER', 'lower', 'Upperlower', 'A_B', 'A_b', 'Älower', 'Aé', 'A1b'}
local literals = {'0', '-9223372036854775808', '9223372036854775807', '1.25', '-1.25', '-0.0', 'v:null', 'v:true', '[]', '{}', '""', '"a\\n\\r\\\\\\\"é é"'}
for _, name in ipairs(names) do
  for _, literal in ipairs(literals) do
    local assigned, assignment = pcall(vim.api.nvim_exec2, 'let g:' .. name .. ' = ' .. literal, {output=true})
    if not assigned then
      rows[#rows + 1] = {name=name, literal=literal, error=assignment}
    else
    local path = directory .. '/session'
    local ok, result = pcall(vim.api.nvim_exec2, 'mksession! ' .. vim.fn.fnameescape(path), {output=true})
    assert(ok, tostring(result))
    local globals = {}
    for _, line in ipairs(vim.fn.readfile(path, 'b')) do
      if line:sub(1, 4) == 'let ' and line:find(name, 1, true) then globals[#globals + 1] = line end
    end
    rows[#rows + 1] = {name=name, literal=literal, globals=globals, output=result.output}
    vim.cmd('unlet g:' .. name)
    end
  end
end
vim.fn.writefile({vim.json.encode(rows)}, assert(os.getenv('REOVIM_REPORT')))
vim.cmd('qa!')
