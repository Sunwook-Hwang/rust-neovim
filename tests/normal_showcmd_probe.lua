-- Observe pending input through ext_messages, and completed Visual selections in %S.
local root = vim.fs.dirname(vim.fs.dirname(debug.getinfo(1, 'S').source:sub(2)))
local build = vim.fs.dirname(vim.fs.dirname(assert(os.getenv('NVIM_PRG'))))
package.path = root .. '/upstream/neovim/?.lua;' .. build .. '/?.lua;' .. package.path
local n = require('test.functional.testnvim')()
local report = {}

local function setup(ext)
  n.clear({merge = false, args = {'--embed', '--headless', '-u', 'NONE', '-i', 'NONE', '-n'}})
  n.api.nvim_ui_attach(60, 16, {rgb = true, ext_linegrid = true, ext_messages = ext})
  n.exec_lua([[
    vim.api.nvim_buf_set_lines(0, 0, -1, false, {'abc 한글', 'a wide 界', 'last'})
    vim.cmd('set showcmd laststatus=2 showtabline=2 statusline=%S tabline=%S')
  ]])
end

local function shown()
  local last
  while true do
    local msg = n.next_msg(30)
    if not msg then break end
    if msg[1] == 'notification' and msg[2] == 'redraw' then
      for _, event in ipairs(msg[3]) do
        if event[1] == 'msg_showcmd' then
          for i = 2, #event do
            local text = {}
            for _, chunk in ipairs(event[i][1]) do text[#text + 1] = chunk[2] end
            last = table.concat(text)
          end
        end
      end
    end
  end
  return last
end

setup(true)
shown()
for _, step in ipairs({{'1', '1'}, {'2', '12'}, {'<Del>', '1'}, {'<Esc>', ''}, {'g', 'g'}, {'<Esc>', ''}}) do
  local key = step[1]
  n.feed(key)
  local text = shown()
  assert(text == step[2], 'unexpected msg_showcmd after ' .. key)
  report[#report + 1] = {key, text}
end
n.get_session():close()

for _, loc in ipairs({'statusline', 'tabline'}) do
  setup(false)
  n.command('set showcmdloc=' .. loc)
  for _, test in ipairs({
    {'inclusive', 'gg04lv2l', '3-7'},
    {'exclusive', 'gg04lv2l', '2-6'},
    {'inclusive', 'gg0<C-v>j3l', '2x4'},
    {'inclusive', 'gg0Vj', '2'},
  }) do
    n.command('set selection=' .. test[1])
    n.feed(test[2])
    shown()
    local text = n.api.nvim_eval_statusline('%S', {use_tabline = loc == 'tabline'}).str
    assert(text == test[3], loc .. ' expected ' .. test[3] .. ', got ' .. text)
    report[#report + 1] = {loc, test[1], test[2], text}
    n.feed('<Esc>')
    n.poke_eventloop()
  end
  n.get_session():close()
end
local out = assert(io.open(assert(os.getenv('REOVIM_REPORT')), 'w'))
out:write(vim.json.encode(report))
out:close()
os.exit(0)
