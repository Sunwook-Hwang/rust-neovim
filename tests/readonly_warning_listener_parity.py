#!/usr/bin/env python3
"""A command goes on with the text, the cursor and the window that FileChangedRO left, as in nvim.

The first change of a readonly buffer fires FileChangedRO in the middle of the command, and its listener can
delete lines, change them, or go to another window. Several commands of rvim went on with what they had looked
up before: `:move` copied lines of the old buffer into the one of the other window (#874), `:s` of a plain text
wrote back the line that the listener had replaced and `:retab` too (#870), `C` took the cursor back one column
too many (#873), and `g~iw` went on in the line below when its own had become short.

Every command runs with every listener. Where nvim reads memory that it freed (:retab, and an operator on a line
that became shorter) the text is held against what the listener left instead, and nvim does not run the command:
on 2026-12-31 it went on in freed memory until it had 17 GB.

usage: readonly_warning_listener_parity.py [binary]
"""

import json
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local api, fn = vim.api, vim.fn
local out = {}
vim.cmd('set hidden noswapfile nomore report=99999 shortmess=aoOtTWIcCqFSs')
local text = { '  one alpha beta', '\ttwo (x, y) 12 gamma', 'three foo bar foo', '    four 7 delta. End', 'five  foo', '\tsix zeta eta' }
local other, twin
local listeners = {
  { 'nothing', function() end },
  { 'delete all', function() vim.cmd('%delete _') end },
  { 'delete below', function() vim.cmd('2,$delete _') end },
  { 'delete first', function() vim.cmd('1delete _') end },
  { 'delete this', function() vim.cmd('.delete _') end },
  { 'short line', function() fn.setline('.', 'Q') end },
  { 'every line', function() for i = 1, fn.line('$') do fn.setline(i, 'R' .. i) end end },
  { 'lines above', function() fn.append(0, { 'n1', 'n2 foo' }) end },
  { 'more lines', function() vim.cmd('%delete _') fn.setline(1, fn['repeat']({ 'foo M foo, one two' }, 12)) end },
  { 'join', function() vim.cmd('%join') end },
  { 'first to last', function() vim.cmd('1move $') end },
  { 'first column', function() fn.cursor(1, 1) end },
  { 'last line', function() fn.cursor(fn.line('$'), 99) end },
  { 'other window', function() api.nvim_set_current_win(other) end },
  { 'twin window', function() api.nvim_set_current_win(twin) end },
  { 'other buffer', function() vim.cmd('enew!') end },
  { 'wipe', function() vim.cmd('bwipe!') end },
}
local commands = vim.split([[
x|D|dd|dw|dj|d$|diw|dgg|vjd|J|3J|~|g~iw|g~~|gUj|g??|VjU|rZ|3rZ|CNEW<Esc>|c$N<Esc>|cwNEW<Esc>|ccNEW<Esc>|cjN<Esc>|sN<Esc>|<C-V>jlcN<Esc>|<C-V>jAN<Esc>
iab<Esc>|Aab<Esc>|oab<Esc>|Oab<Esc>|i<BS><Esc>|i<C-U><Esc>|Rab<Esc>|p|P|"ap|V"ap|]p|>>|<lt><lt>|>j|==|gqq|<C-A>|<C-X>|Vjg<C-A>|&
:s/foo/X/|:%s/foo/X/g|:%s/o/\\0-/g|:%s/$/!/|:2,4s/e/E/|:%s/foo/\=line('.')/|:g/foo/d|:g/^/m0|:g/foo/t.|:g/foo/s//0/
:move 0|:move $|:1,3move 5|:3,5move 0|:2move 4|:t.|:t0|:1,3t5|:3,5t0|:d|:2,4d|:$d|:%d|:2,4j|:%j!|:2,4>|:2,4<lt>|:%normal! Ay|:r text|:2,4!cat
:retab|:retab! 4|:1,5retab!|:%retab 3|:sort|:%sort!|:%center 40|:%right 40|:%left 2|:put a|:0put a|:undo
=setline(3, 'S')|=setline(3, ['S', 'T', 'U', 'V', 'W'])|=append(3, ['S', 'T'])|=append('$', 'S')|=deletebufline('%', 2, 4)
=nvim_buf_set_lines(0, 2, 4, v:false, ['A', 'B', 'C'])|=nvim_buf_set_lines(0, 3, 5, v:false, [])|=nvim_buf_set_text(0, 2, 1, 2, 5, ['T'])
=nvim_buf_set_text(0, 1, 1, 3, 5, ['T', 'U'])|=nvim_put(['P', 'Q'], 'l', v:true, v:true)|=nvim_put(['P', 'Q'], 'c', v:false, v:true)
]], '[|\n]', { trimempty = true })
local function lines(b) return api.nvim_buf_is_valid(b) and api.nvim_buf_get_lines(b, 0, -1, false) or 'gone' end
local function run(at, command, name, change)
  local case = ('%s at %d,%d, listener: %s'):format(command, at[1], at[2], name)
  if vim.env.IS_NVIM and (case:find('retab', 1, true) or vim.startswith(case, 'g~iw at 3,7, listener: every line')) then
    out[#out + 1] = vim.json.encode({ case = case })
    return
  end
  vim.cmd('silent! only! | silent! %bwipe!')
  vim.cmd('edit! ro | setl ts=8 sw=4 noet')
  local buffer, window = api.nvim_get_current_buf(), api.nvim_get_current_win()
  api.nvim_buf_set_lines(0, 0, -1, false, text)
  vim.cmd('vsplit') twin = api.nvim_get_current_win() fn.cursor(5, 2)
  vim.cmd('new other') other = api.nvim_get_current_win()
  api.nvim_buf_set_lines(0, 0, -1, false, { 'OTHER 1 foo', 'OTHER 2' })
  local beside = api.nvim_get_current_buf()
  api.nvim_set_current_win(window)
  fn.setreg('"', 'reg', 'c') fn.setreg('a', { 'l1', 'l2' }, 'l') fn.setreg('/', 'foo')
  vim.bo.modified = false vim.bo.readonly = true
  fn.cursor(at) vim.v.errmsg = ''
  local left
  api.nvim_create_autocmd('FileChangedRO', { once = true, callback = function()
    vim.bo.readonly = false
    pcall(change)
    left = lines(buffer)
  end })
  local kind, rest, ok, got = command:sub(1, 1), command:sub(2):gsub('<lt>', '<'), nil, nil
  if kind == ':' then ok, got = pcall(api.nvim_exec2, rest, { output = true })
  elseif kind == '=' then ok, got = pcall(api.nvim_exec2, 'echo ' .. rest, { output = true })
  else ok, got = pcall(api.nvim_feedkeys, vim.keycode(command), 'nx', false) end
  api.nvim_clear_autocmds({ event = 'FileChangedRO' })
  if api.nvim_get_mode().mode ~= 'n' then vim.cmd('normal! \27') end
  local now = api.nvim_get_current_win()
  got = type(got) == 'table' and got.output or tostring(got)
  out[#out + 1] = vim.json.encode({
    case = case, left = left or vim.NIL, text = lines(buffer), other = lines(beside),
    window = now == other and 'other' or now == twin and 'twin' or 'own', cursor = api.nvim_win_get_cursor(0), register = fn.getreg('"'),
    marks = { fn.getpos("'["), fn.getpos("']") }, said = got .. '\n' .. vim.v.errmsg,
  })
end
for _, at in ipairs({ { 3, 7 }, { 1, 1 } }) do for _, command in ipairs(commands) do for _, listener in ipairs(listeners) do
  run(at, command, listener[1], listener[2])
end end end
fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""


# nvim goes on in the first line after the listener has replaced it: in memory that it freed. Now and then it finds an `o`
# there that is in no text, or ends. It is asked again then.
IN_FREED = ":%s/o/\\\\0-/g at "


def run(binary: str, **more: str) -> list[dict]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(SCRIPT)
        (home / "text").write_text("R one\nR two\n")
        out = home / "out"
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua"], cwd=home,
            env=editor_env(binary, home, OUT=str(out), **more),
            stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=300,
        )  # fmt: skip
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-900:]}"
        return [json.loads(line) for line in out.read_text(errors="replace").splitlines()]


def run_nvim(tries: int = 3) -> list[dict]:
    try:
        return run(str(oracle_path()), IS_NVIM="1")
    except AssertionError:
        if tries == 1:
            raise
        return run_nvim(tries - 1)


def errors(said: str) -> list[str]:
    """What was said. How often a line that is gone is asked for (E315, and E320 and E322 after it) depends on
    how a command is built, and so does which one was last."""
    return sorted({"E315" if number in ("E320", "E322") else number for number in re.findall(r"\bE\d+(?=:)", said)})


def freed(case: str) -> bool:
    """nvim goes on in memory that it freed, or past the end of a line."""
    return "retab" in case or case.startswith("g~iw at 3,7, listener: every line")


def squeezed(text: list[str]) -> list[str]:
    return ["".join(line.split()) for line in text]


def wrong(ours: dict, theirs: dict) -> list[str]:
    if freed(ours["case"]):
        if ours["left"] is None:
            return ["left"]
        if "retab" in ours["case"]:
            kept = squeezed(ours["text"]) == squeezed(ours["left"])
        else:
            kept = [a.lower() for a in ours["text"]] == [a.lower() for a in ours["left"]]
            kept = kept and all(a == b for i, (a, b) in enumerate(zip(ours["text"], ours["left"])) if i != 2)
        return [] if kept and ours["other"] == ["OTHER 1 foo", "OTHER 2"] else ["text"]
    bad = [key for key in theirs if key != "said" and ours[key] != theirs[key]]
    return bad + ["said"] * (errors(ours["said"]) != errors(theirs["said"]))


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    with ThreadPoolExecutor(2) as pool:
        ours, theirs = pool.submit(run, rvim), pool.submit(run_nvim)
        got, want = ours.result(), theirs.result()
    assert [row["case"] for row in got] == [row["case"] for row in want] and len(want) > 3000, (len(got), len(want))
    for _ in range(3):
        differ = [at for at, rows in enumerate(zip(got, want)) if wrong(*rows)]
        if not differ or any(not got[at]["case"].startswith(IN_FREED) for at in differ):
            break
        again = run_nvim()
        for at in differ:
            want[at] = again[at]
    bad = 0
    for ours, theirs in zip(got, want):
        if keys := wrong(ours, theirs):
            bad += 1
            if bad <= 25:
                print(f"FAIL {ours['case']}: listener left {ours['left']}")
                for key in keys:
                    print(f"     {key}: rvim {str(ours[key])[:400]}\n     {key}: nvim {str(theirs.get(key))[:400]}")
    print(f"commands that a listener of FileChangedRO interrupts: {len(want)} cases, {bad} wrong")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
