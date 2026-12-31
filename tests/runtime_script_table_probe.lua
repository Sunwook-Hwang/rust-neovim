local root = vim.fn.tempname()
vim.fn.mkdir(root)
local reports = {}
local function record(value) reports[#reports + 1] = value end
for i = 1, 30 do
  local name = root .. '/file ' .. i .. '.vim'
  vim.fn.writefile({'let s:count = get(s:, "count", 0) + 1', 'let g:script_id = expand("<SID>")'}, name)
  vim.cmd.source(vim.fn.fnameescape(name))
  local matches = vim.fn.getscriptinfo({name = 'file ' .. i .. '\\.vim$'})
  assert(#matches == 1, i)
  local id = matches[1].sid
  vim.cmd.source(vim.fn.fnameescape(name))
  local info = vim.fn.getscriptinfo({sid = id})[1]
  record({i, info.sid == id, info.variables.count, vim.g.script_id == '<SNR>' .. id .. '_'})
end
local lua = root .. '/nested.lua'
vim.fn.writefile({'vim.g.runtime_seen_lua = (vim.g.runtime_seen_lua or 0) + 1'}, lua)
vim.cmd.source(vim.fn.fnameescape(lua))
vim.cmd.source(vim.fn.fnameescape(lua))
record({vim.g.runtime_seen_lua, #vim.fn.getscriptinfo({name='nested\\.lua$'})})
record(vim.fn.execute('filter /file 19\\.vim/ scriptnames'):match('file 19%.vim') ~= nil)
vim.fn.delete(root, 'rf')
vim.fn.writefile({vim.json.encode(reports)}, assert(vim.env.REOVIM_REPORT))
