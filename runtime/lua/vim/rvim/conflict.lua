-- A file and its buffer have both changed, or the file is gone: what the user sees, and what can be done.
-- The editor loads this at the first conflict (crates/ui/src/live_files/show.rs).

local M = {}
local api = vim.api

local ns = api.nvim_create_namespace('nvim.rvim.conflict')
local labels = {
  conflict = ' the file changed too :RvimConflict ',
  gone = ' the file is gone ',
}
local messages = {
  conflict = '%s was changed by another program too, see :RvimConflict',
  gone = '%s is gone, :w writes it again',
}
local shown = {} --- @type table<integer, string>
local tops = {} --- @type table<integer, integer>

local function draw(_, win, buf, top)
  local label = labels[shown[buf]]
  if label and tops[win] ~= top then
    -- Rows that only move are not drawn again: neither the label that goes nor the one that comes.
    tops[win] = top
    vim.schedule(function()
      if api.nvim_win_is_valid(win) then
        api.nvim__redraw({ win = win, valid = false })
      end
    end)
  end
  if label and top < api.nvim_buf_line_count(buf) then
    api.nvim_buf_set_extmark(buf, ns, top, 0, {
      ephemeral = true,
      virt_text = { { label, 'WarningMsg' } },
      virt_text_pos = 'right_align',
      priority = 4096,
    })
  end
  return false
end

--- @param buf integer
--- @param kind string `conflict`, `gone`, or empty when there is nothing to show
function M.update(buf, kind)
  shown[buf] = kind ~= '' and kind or nil
  tops = {}
  api.nvim_set_decoration_provider(ns, next(shown) and { on_win = draw } or {})
  if api.nvim_buf_is_valid(buf) then
    vim.b[buf].rvim_file = shown[buf]
    if api.nvim_buf_is_loaded(buf) then
      api.nvim__redraw({ buf = buf, valid = false, statusline = true, winbar = true })
    end
  end
end

--- A message that leaves room for the ruler, so that nobody has to press a key to go on typing.
--- @param text string
--- @param highlight string
local function say(text, highlight)
  local room = vim.v.echospace
  if vim.fn.strdisplaywidth(text) > room then
    text = vim.fn.strcharpart(text, 0, math.max(math.floor(room / 2) - 3, 1)) .. '...'
  end
  vim.cmd.redraw()
  api.nvim_echo({ { text, highlight } }, true, {})
end

local untold = {} --- @type { [1]: integer, [2]: string }[]

--- One message, however many files it is about.
local function flush()
  if api.nvim_get_mode().mode:find('^[cr]') then
    return vim.defer_fn(flush, 100)
  end
  local names, is_conflict = {}, false
  for _, it in ipairs(untold) do
    if api.nvim_buf_is_valid(it[1]) and shown[it[1]] == it[2] then
      names[#names + 1] = vim.fn.fnamemodify(api.nvim_buf_get_name(it[1]), ':t')
      is_conflict = is_conflict or it[2] == 'conflict'
    end
  end
  untold = {}
  if #names == 0 then
    return
  end
  local text = messages[is_conflict and 'conflict' or 'gone']
  local what = #names == 1 and ('"%s"'):format(names[1]) or ('"%s" and %d more'):format(names[1], #names - 1)
  local room = vim.v.echospace - #text + 2
  if vim.fn.strdisplaywidth(what) > room then
    what = vim.fn.strcharpart(what, 0, math.max(math.floor(room / 2) - 3, 1)) .. '...'
  end
  say(text:format(what), 'WarningMsg')
end

--- @param buf integer
--- @param kind string
function M.tell(buf, kind)
  untold[#untold + 1] = { buf, kind }
  if #untold == 1 then
    vim.schedule(flush)
  end
end

--- Opens the file beside the buffer, both in diff mode.
--- @param buf integer
local function compare(buf)
  local win = vim.fn.bufwinid(buf)
  if win < 0 then
    vim.cmd.sbuffer(buf)
    win = api.nvim_get_current_win()
  end
  api.nvim_set_current_win(win)
  local name, filetype = api.nvim_buf_get_name(buf), vim.bo[buf].filetype
  vim.cmd('leftabove vertical new')
  local file = api.nvim_get_current_buf()
  vim.bo[file].buftype = 'nofile'
  vim.bo[file].bufhidden = 'wipe'
  vim.bo[file].swapfile = false
  vim.cmd('silent noautocmd keepalt read ++edit ' .. vim.fn.fnameescape(name))
  vim.cmd('silent keepjumps 1delete _')
  vim.bo[file].filetype = filetype
  vim.bo[file].modifiable = false
  vim.cmd.diffthis()
  api.nvim_set_current_win(win)
  vim.cmd.diffthis()
end

--- @param choice string `mine`, `file`, `merge` or `compare`
--- @param buf integer
local function choose(choice, buf)
  if choice == 'compare' then
    return compare(buf)
  end
  local places, problem = vim.rvim.live.resolve(buf, choice)
  if not places then
    say(problem, 'ErrorMsg')
  elseif places > 0 then
    say(('Both changed %d place(s), marked with "<<<<<<<"'):format(places), 'WarningMsg')
  end
end

local choices = { 'mine', 'file', 'merge', 'compare' }
local explained = {
  mine = 'Keep mine: the next :w writes it over the file',
  file = 'Take the file: undo gives my text back',
  merge = 'Merge both, with marks where they are in the same lines',
  compare = 'Compare',
}

api.nvim_create_user_command('RvimConflict', function(args)
  local buf = api.nvim_get_current_buf()
  local kind = vim.b[buf].rvim_file
  if not kind then
    return api.nvim_echo({ { 'There is no conflict in this buffer' } }, false, {})
  elseif args.args ~= '' then
    if not vim.list_contains(choices, args.args) then
      return say('Not a choice: ' .. args.args, 'ErrorMsg')
    end
    return choose(args.args, buf)
  end
  local offered = kind == 'gone' and { 'mine' } or choices
  vim.ui.select(offered, {
    prompt = 'The file and the buffer have both changed:',
    format_item = function(choice)
      return explained[choice]
    end,
  }, function(choice)
    if choice and api.nvim_buf_is_loaded(buf) then
      choose(choice, buf)
    end
  end)
end, {
  nargs = '?',
  desc = 'What to do when a file and its buffer have both changed',
  complete = function(lead)
    return vim.tbl_filter(function(choice)
      return vim.startswith(choice, lead)
    end, choices)
  end,
})

return M
