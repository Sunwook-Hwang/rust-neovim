#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
"""A parse that ends with its time slice tells who asked for it of the tree, as in nvim 0.12.6.

`parse()` gives nothing back when its 3 ms are over, and who asked registers its callbacks after that: the first
`foldexpr` does. A tree that was told of before that left a file without folds until its next edit.

The clock of both editors jumps by 4 ms, each time that it is read or now and then, so any parse can be the one that
ends with its slice. `events` are the callbacks of a parser in their order, `folds` the levels of all lines after an
edit, a reload or another parse came while the first one waited.

usage: ts_parse_slice_order_parity.py <binary>
"""

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

START = r"""
local real, late, chance = vim.uv.hrtime, 0, tonumber(vim.env.CHANCE)
math.randomseed(tonumber(vim.env.SEED))
vim.uv.hrtime = function() if math.random() < chance then late = late + 4e6 end return real() + late end
local api, ts = vim.api, vim.treesitter
vim.o.columns, vim.o.lines, vim.o.swapfile, vim.o.redrawtime = 60, 22, false, 1000000
local T = { '# Title', '', '```lua', 'local x = {', '  1,', '}', '```', '- item `code`', '  more *text*', '> quote', '## Part' }
local lines = {}
for i = 1, tonumber(vim.env.LINES_OF_FILE) do lines[i] = T[(i - 1) % #T + 1] end
local function wait(ms) vim.wait(ms, function() return false end, 1) end
local out = {}
"""

EVENTS = START + r"""
local text = table.concat(lines, '\n') .. '\n'
local function log(name, source, range)
  local parser = type(source) == 'number' and ts.get_parser(source, 'markdown') or ts.get_string_parser(source, 'markdown')
  local list, is_done = {}, false
  local r = parser:parse(range, function(err, trees) list[#list + 1] = 'parsed ' .. tostring(err) .. ' ' .. #(trees or {}) is_done = true end)
  list[#list + 1] = r and 'returns trees' or 'returns nothing'
  parser:register_cbs({ on_changedtree = function(changes, tree)
    list[#list + 1] = 'changedtree ' .. tree:root():type() .. ' ' .. vim.inspect(changes, { newline = '', indent = '' })
  end })
  vim.wait(20000, function() return is_done end, 1)
  wait(20)
  out[#out + 1] = name .. ': ' .. table.concat(list, ', ')
end
local buf = api.nvim_create_buf(true, false)
api.nvim_buf_set_lines(buf, 0, -1, false, lines)
log('buffer', buf, nil)
buf = api.nvim_create_buf(true, false)
api.nvim_buf_set_lines(buf, 0, -1, false, lines)
log('buffer, range', buf, { 0, 0, 12, 0 })
log('string', text, nil)
vim.fn.writefile(out, vim.env.OUT)
"""

FOLDS = START + r"""
local file = vim.env.OUT .. '.md'
-- No embedded language: in nvim too the clock decides whether its folds count.
for i, line in ipairs(lines) do lines[i] = line == '```lua' and '```' or line end
vim.fn.writefile(lines, file)
local meanwhile = {
  nothing = function() end,
  wait = function() wait(1) end,
  parse = function() ts.get_parser(0):parse() end,
  ['parse all'] = function() ts.get_parser(0):parse(true) end,
  append = function() api.nvim_buf_set_lines(0, 5, 5, false, { '# New', '', 'text' }) end,
  delete = function() api.nvim_buf_set_lines(0, 3, 30, false, {}) end,
  ['delete all'] = function() vim.cmd('silent %delete _') vim.cmd('silent undo') end,
  reload = function() vim.cmd('edit!') end,
  split = function() vim.cmd('split') end,
  unload = function() vim.cmd('enew') vim.cmd('bunload! ' .. vim.fn.bufnr(file)) wait(5) vim.cmd.edit(file) end,
  wipe = function() vim.cmd('enew') vim.cmd('bwipeout! ' .. vim.fn.bufnr(file)) wait(5) vim.cmd.edit(file) end,
}
vim.cmd('filetype on') -- without the plugins: that of Markdown starts the highlighter, whose parse is the first one then
api.nvim_create_autocmd('FileType', { pattern = 'markdown', callback = function()
  vim.wo.foldmethod, vim.wo.foldlevel = 'expr', 99
  vim.wo.foldexpr = 'v:lua.vim.treesitter.foldexpr()'
  if vim.env.WITH_COLORS == '1' then ts.start() end
end })
for _, waited in ipairs({ false, true }) do
  for name, change in vim.spairs(meanwhile) do
    vim.v.errmsg = ''
    vim.cmd('silent! only | silent! %bwipeout!')
    vim.cmd.edit(file)
    if waited then vim.cmd('redraw') end
    vim.fn.foldlevel(1)
    change()
    local levels, last, same = '', nil, 0
    vim.wait(20000, function()
      vim.cmd('redraw')
      levels = ''
      for i = 1, vim.fn.line('$') do levels = levels .. vim.fn.foldlevel(i) end
      same = levels == last and same + 1 or 0
      last = levels
      return same > (levels:find('[1-9]') and 15 or 60)
    end, 2)
    out[#out + 1] = ('%s%s: %d lines %s %s'):format(name, waited and ' after a redraw' or '', #levels, vim.fn.sha256(levels):sub(1, 12), vim.v.errmsg) .. ' ' .. levels:sub(1, 60)
  end
end
vim.fn.writefile(out, vim.env.OUT)
"""


def run(binary, script, **env):
    with tempfile.TemporaryDirectory(prefix="ts-slice-") as home:
        out, file = Path(home) / "out", Path(home) / "run.lua"
        file.write_text(script)
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {file}", "-c", "qa!"],
            env=editor_env(binary, home, OUT=str(out), **env), cwd=home, capture_output=True, text=True, errors="replace",
            timeout=120, stdin=subprocess.DEVNULL,
        )
        lines = out.read_text().splitlines() if out.exists() else [f"no answers, exit {done.returncode}"]
        return lines + [line.replace(home, "") for line in done.stderr.splitlines() if "rror" in line or "E5" in line]


def main():
    binary, nvim = str(Path(sys.argv[1]).resolve()), str(pinned_nvim())
    # Without a delay the speed of the editor says whether the slice is enough.
    cases = [("events", EVENTS, {"CHANCE": "1", "SEED": "1", "LINES_OF_FILE": size}) for size in ("30", "300")]
    cases += [("folds", FOLDS, {"CHANCE": chance, "SEED": str(seed), "LINES_OF_FILE": size, "WITH_COLORS": colors})
              for chance, seeds in (("0", 1), ("0.3", 4), ("1", 1)) for seed in range(seeds)
              for size in ("30", "700") for colors in ("0", "1")]
    wrong = answers = 0
    with ThreadPoolExecutor(4) as pool:
        # What the folds are does not depend on the clock in nvim, so its answers are those without a delay.
        wanted = pool.map(lambda case: run(nvim, case[1], **case[2] | ({"CHANCE": "0"} if case[0] == "folds" else {})), cases)
        got = pool.map(lambda case: run(binary, case[1], **case[2]), cases)
        for (name, _, env), want, have in zip(cases, wanted, got):
            answers += len(want)
            differ = [(a, b) for a, b in zip(want, have) if a != b]
            if not differ and len(want) == len(have) == (3 if name == "events" else 22):
                continue
            wrong += 1
            print(name, env, f"{len(differ)} of {len(want)} answers differ, rvim has {len(have)}")
            for a, b in differ[:3] or [(want[-1], have[-1])]:
                print("   nvim", a[:400])
                print("   rvim", b[:400])
    if wrong:
        sys.exit(f"FAIL: {wrong} of {len(cases)} runs differ from nvim")
    print(f"PASS: {len(cases)} runs, {answers} answers as in nvim")


if __name__ == "__main__":
    main()
