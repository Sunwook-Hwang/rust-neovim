-- Differential checks of native history, digraph, mapping and register contracts.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  local text = vim.inspect({ok, value})
  report[#report + 1] = {label, (text:gsub('.', function(c) return ('%02x'):format(c:byte()) end))}
end
for _, length in ipairs({0, 1, 5, 20}) do
  vim.o.history = length
  for _, kind in ipairs({':', '/', '?', '=', '@', '>'}) do
    record('history clear ' .. kind, function() return vim.fn.histdel(kind) end)
    for i = 1, 25 do
      record('history add ' .. kind .. i, function() return vim.fn.histadd(kind, 'a🙂' .. (i % 7)) end)
    end
    for index = -24, 24 do
      record('history get ' .. kind .. index, function()
        return {vim.fn.histnr(kind), vim.fn.histget(kind, index)}
      end)
    end
    record('history pattern ' .. kind, function() return vim.fn.histdel(kind, 'a.*3') end)
    for index = -6, 6 do
      record('history delete ' .. kind .. index, function() return vim.fn.histdel(kind, index) end)
    end
  end
end
for _, pair in ipairs({'a:', 'AE', 'ss', 'Co', '12', 'ZZ', 'a '}) do
  record('digraph ' .. pair, function() return vim.fn.digraph_get(pair) end)
end
for _, value in ipairs({'a', '🙂', '한', 'á', '', 'ab'}) do
  record('digraph set ' .. value, function() return vim.fn.digraph_set('zZ', value) end)
  record('digraph read', function() return vim.fn.digraph_get('zZ') end)
end
record('digraph list', function() return vim.fn.digraph_getlist(false) end)
for _, mode in ipairs({'n', 'i', 'c', 'v', 'x', 's', 'o', 't'}) do
  for _, lhs in ipairs({'abc', '<C-X>', '<Tab>', '<S-Tab>', '한🙂'}) do
    for _, local_map in ipairs({false, true}) do
      record('map set ' .. mode .. lhs .. tostring(local_map), function()
        vim.api.nvim_set_keymap(mode, lhs, 'rhs🙂', {noremap=true, silent=true, nowait=true, desc='test'})
        if local_map then vim.api.nvim_buf_set_keymap(0, mode, lhs, 'local', {noremap=false}) end
        local map = vim.fn.maparg(lhs, mode, false, true)
        -- Function tests focus on semantic fields, not contextual script line IDs.
        map.sid, map.scriptversion, map.lnum = nil, nil, nil
        return map
      end)
      record('map check ' .. mode .. lhs, function() return vim.fn.mapcheck(lhs, mode) end)
      record('map remove ' .. mode .. lhs, function()
        if local_map then vim.api.nvim_buf_del_keymap(0, mode, lhs) end
        vim.api.nvim_del_keymap(mode, lhs)
        return vim.fn.maparg(lhs, mode)
      end)
    end
  end
end
for _, register in ipairs({'a', 'A', '0', '1', '-', '_', '/', '=', 'z', 'Z'}) do
  for _, value in ipairs({'', 'abc', '한🙂', 'a\nb', {'a', '', '🙂'}}) do
    for _, kind in ipairs({'v', 'V', '\022', '\0224'}) do
      record('set register ' .. register .. kind, function() return vim.fn.setreg(register, value, kind) end)
      record('get register ' .. register, function()
        return {vim.fn.getreg(register, 1), vim.fn.getreg(register, 1, true), vim.fn.getregtype(register)}
      end)
    end
  end
end
local file = assert(io.open(vim.env.REOVIM_REPORT, 'w'))
file:write(vim.json.encode(report))
file:close()
vim.cmd('qa!')
