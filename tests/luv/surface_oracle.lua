local uv = require('luv')
local rows = {}

local function add_entries(prefix, tbl)
  for key, value in pairs(tbl) do
    if type(key) == 'string' then
      local kind = type(value)
      local detail = (kind == 'number' or kind == 'string') and '=' .. tostring(value) or ''
      rows[#rows + 1] = prefix .. key .. ' ' .. kind .. detail
    end
  end
end

add_entries('luv.', uv)
add_entries('luv.constants.', uv.constants)
add_entries('luv.errno.', uv.errno)

for key, value in pairs(debug.getregistry()) do
  if type(key) == 'string' and (key:match('^uv_') or key == 'luv_work_ctx') and type(value) == 'table' then
    add_entries(key .. '.', value)
    if type(value.__index) == 'table' then
      add_entries(key .. '.__index.', value.__index)
    end
  end
end

table.sort(rows)
io.stdout:write(table.concat(rows, '\n') .. '\n')
