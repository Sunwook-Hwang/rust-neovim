-- Every edit of a large file, its undo and its redo: what the buffer is after each step, and the work
-- of the step. Run by large_file_operation_matrix_parity.py, which puts the work() counter in front.
local file, out, listen, names = unpack(vim.g.matrix)
local report = {}
local events, event_sum = 0, 0

local function state()
  local lines = vim.api.nvim_buf_get_lines(0, 0, -1, true)
  local count = #lines
  local function mark(name)
    return table.concat(vim.api.nvim_buf_get_mark(0, name), ',')
  end
  local bytes = {}
  for part = 0, 8 do
    local lnum = 1 + math.floor((count - 1) * part / 8)
    local byte = vim.fn.line2byte(lnum)
    bytes[#bytes + 1] = byte .. '/' .. vim.fn.byte2line(byte) .. '/' .. vim.fn.byte2line(byte - 1)
  end
  local extmarks = {}
  for _, extmark in ipairs(vim.api.nvim_buf_get_extmarks(0, -1, 0, -1, {})) do
    extmarks[#extmarks + 1] = extmark[2] .. ',' .. extmark[3]
  end
  local tree = vim.fn.undotree()
  return {
    text = vim.fn.sha256(table.concat(lines, '\n')),
    lines = count,
    bytes = table.concat(bytes, ' ') .. ' ' .. vim.fn.line2byte(count + 1),
    marks = table.concat({ mark('a'), mark('b'), mark('['), mark(']'), mark('.') }, ' '),
    extmarks = table.concat(extmarks, ' '),
    cursor = table.concat(vim.api.nvim_win_get_cursor(0), ','),
    undo = tree.seq_cur .. '/' .. tree.seq_last .. '/' .. tree.save_cur,
    tick = vim.b.changedtick,
    modified = vim.bo.modified,
    events = events .. '/' .. event_sum,
  }
end

local function step(name, run)
  -- The strings of the last state() are not freed at the cost of this step.
  collectgarbage()
  collectgarbage('stop')
  local before = work()
  local ok, message = pcall(run)
  local used = work() - before
  collectgarbage('restart')
  local after = state()
  after.name, after.work = name, used
  after.message = ok and tostring(message) or 'error: ' .. tostring(message)
  report[#report + 1] = after
end

local function ex(command)
  return function()
    local said = vim.api.nvim_exec2(command, { output = true }).output
    return (said:gsub('%d+ seconds? ago', '<time>'):gsub('%d%d:%d%d:%d%d', '<time>'))
  end
end

local function open()
  vim.cmd('silent edit! ' .. file)
  local count = vim.api.nvim_buf_line_count(0)
  local middle = math.floor(count / 2)
  vim.api.nvim_buf_set_mark(0, 'a', 3, 1, {})
  vim.api.nvim_buf_set_mark(0, 'b', middle + 10, 2, {})
  local space = vim.api.nvim_create_namespace('matrix')
  for _, row in ipairs({ 0, 5, middle, count - 1 }) do
    vim.api.nvim_buf_set_extmark(0, space, row, 1, {})
  end
  if listen then
    vim.api.nvim_buf_attach(0, false, {
      on_bytes = function(_, _, _, row, col, byte, old_row, old_col, old_byte, new_row, new_col, new_byte)
        events = events + 1
        event_sum = (event_sum * 31 + row + 3 * col + 5 * byte + 7 * old_row + 11 * old_col + 13 * old_byte
          + 17 * new_row + 19 * new_col + 23 * new_byte) % 2 ^ 40
      end,
    })
  end
  vim.api.nvim_win_set_cursor(0, { middle, 0 })
  return count, middle
end

-- Many single edits, so that the work of one of them is not lost in the start of a command.
local function each(times, command)
  return function()
    for i = 1, times do
      vim.cmd((command:gsub('LNUM', tostring(i))))
    end
  end
end

local function edits(count, middle)
  local function many(at)
    return function()
      local lines = {}
      for i = 1, middle do
        lines[i] = i % 3 == 0 and '' or 'new'
      end
      vim.api.nvim_buf_set_lines(0, at, at, true, lines)
    end
  end
  return {
    { 'join all', ex('%join') },
    { 'join all without spaces', ex('%join!') },
    { 'join half', ex('1,' .. middle .. 'join') },
    { 'join from the middle', ex(middle .. ',$join') },
    { 'delete all', ex('silent %delete') },
    { 'delete first half', ex('silent 1,' .. middle .. 'delete') },
    { 'delete the middle', ex('silent ' .. middle / 2 .. ',' .. middle * 1.5 .. 'delete') },
    { 'delete to the end', ex('silent ' .. middle .. ',$delete') },
    { 'substitute all', ex('silent %s/x$/long/') },
    { 'global delete', ex('silent global/x/delete _') },
    { 'global delete some', ex('silent global/1/delete _') },
    { 'copy all to the end', ex('silent %copy $') },
    { 'copy half to the start', ex('silent 1,' .. middle .. 'copy 0') },
    { 'move half to the end', ex('silent 1,' .. middle .. 'move $') },
    { 'many lines at the start', many(0) },
    { 'many lines in the middle', many(middle) },
    { 'many lines at the end', many(count) },
    { 'single lines at the start', each(2000, '1put =\'one\'') },
    { 'single lines in the middle', each(2000, middle .. 'put =\'one\'') },
    { 'single lines at the end', each(2000, '$put =\'one\'') },
    { 'single deletes at the start', each(2000, '1delete _') },
    { 'single deletes in the middle', each(2000, middle .. 'delete _') },
    { 'single deletes at the end', each(2000, '$delete _') },
    { 'single changes', each(2000, 'silent LNUM' .. '0s/x/changed/') },
    { 'join and refill', function()
      vim.cmd('%join')
      many(1)()
      vim.cmd('1delete _')
    end },
    { 'join, empty and refill', function()
      vim.cmd('%join')
      vim.api.nvim_buf_set_lines(0, 0, 1, true, { '' })
      many(0)()
      many(middle / 2)()
      each(500, '1put =\'one\'')()
      each(500, middle .. 'delete _')()
    end },
  }
end

local function written()
  local handle = assert(io.open(out, 'rb'))
  local text = handle:read('*a')
  handle:close()
  return #text .. ' ' .. vim.fn.sha256(text)
end

local function reads(count)
  return function()
    local sum, lnum = 0, 1
    for _ = 1, 50000 do
      lnum = (lnum * 7919 + 13) % count + 1
      sum = sum + #vim.fn.getline(lnum)
    end
    return sum
  end
end

local function places(count)
  return function()
    local sum, lnum = 0, 1
    for _ = 1, 5000 do
      lnum = (lnum * 7919 + 13) % count + 1
      local byte = vim.fn.line2byte(lnum)
      sum = sum + byte + vim.fn.byte2line(byte)
    end
    return sum
  end
end

for _, edit in ipairs(edits(open())) do
  local name, run = unpack(edit)
  if #names == 0 or vim.tbl_contains(names, name) then
    local count = open()
    step(name, run)
    step(name .. ', undo', ex('undo'))
    step(name .. ', redo', ex('redo'))
    step(name .. ', earlier', ex('earlier 1000000'))
    step(name .. ', later', ex('later 1000000'))
    step(name .. ', undo again', ex('undo 0'))
    if name == 'join all' then
      step('random reads', reads(count))
      step('random places', places(count))
      step('write', ex('silent write! ' .. out))
      report[#report].file = written()
      step('redo after write', ex('redo'))
      step('write the joined line', ex('silent write! ' .. out))
      report[#report].file = written()
      step('undo to the written text', ex('earlier 1f'))
      step('edit!', ex('silent edit!'))
    end
    vim.fn.writefile({ vim.json.encode(report) }, vim.g.matrix_report)
  end
end
