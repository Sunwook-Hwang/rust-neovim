-- Actual selected/all/filter getbufinfo parents; unstable wall-clock field omitted.
local rows, ids = {}, {}
for i=1,64 do
  local name = 'structure-buffer-' .. i .. '-한글'
  local id = vim.fn.bufadd(name)
  ids[#ids+1] = {id,name}
  vim.fn.setbufvar(id, '&buflisted', i % 2)
  vim.fn.setbufvar(id, 'payload', {i, '한글🙂'})
  if i % 3 == 0 then
    vim.fn.bufload(id)
    vim.fn.setbufline(id, 1, {'one', '한글🙂', 'three'})
  end
end
local function record(arg, omitted)
  local ok, value
  if omitted then ok,value=pcall(vim.fn.getbufinfo) else ok,value=pcall(vim.fn.getbufinfo,arg) end
  if ok then
    for _,info in ipairs(value) do info.lastused=nil end
    rows[#rows+1]={ok,value}
  else rows[#rows+1]={ok,tostring(value)} end
end
for _,entry in ipairs(ids) do record(entry[1]);record(entry[2]) end
record(nil,true)
for _,arg in ipairs({{}, {buflisted=1}, {bufloaded=1}, {bufmodified=1}, {buflisted=1,bufloaded=1}, {bufloaded=1,bufmodified=1}, 0, -1, 999999, '', 'missing-name', {}, true, {bufloaded='bad'}}) do record(arg) end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT)
vim.cmd('qa!')
