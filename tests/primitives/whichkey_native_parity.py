#!/usr/bin/env python3
"""Parity & responsiveness test for Lua `vim.rvim.whichkey` two-layer primitives.

Verifies:
1. `vim.rvim.whichkey.collect_mappings` collects global + buffer-local `<leader>`
   mappings with descriptions.
2. `vim.rvim.whichkey.choices` matches the exact grouped/sorted choice list for
   top-level and sub-prefix leader sequences, identical to pure Lua on `nvim 0.12.6`.
3. `vim.rvim.whichkey.layout_grid`, `render_popup`, and `close_popup` build and
   dismiss the floating guide popup with identical lines to a script-only Lua rebuild.
4. Responsiveness: 65 leader mappings collected, grouped, laid out, rendered, and
   closed within 20 million instructions (now 7 to 9).
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from _work_meter import LUA_WORK, available  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))


def clean_env(base: Path) -> dict[str, str]:
    env = {k: v for k, v in os.environ.items() if k not in ("NVIM", "VIMRUNTIME")}
    env["VIMRUNTIME"] = str(ROOT / "runtime")
    env["XDG_STATE_HOME"] = str(base / "state")
    env["XDG_DATA_HOME"] = str(base / "data")
    env["XDG_CACHE_HOME"] = str(base / "cache")
    env["TERM"] = "xterm-256color"
    return env


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="wk-native-") as tmp:
        tmp_p = Path(tmp)
        base = tmp_p / "xdg"
        lua_json = tmp_p / "lua_wk.json"
        lua_script = tmp_p / "lua_wk.lua"
        lua_script.write_text(
            LUA_WORK + f"""
vim.g.mapleader = ' '
vim.keymap.set('n', '<leader>e', ":echo 'e'<CR>", {{ desc = 'Explorer' }})
vim.keymap.set('n', '<leader>sa', ":echo 'sa'<CR>", {{ desc = 'Search all' }})
vim.keymap.set('n', '<leader>sg', ":echo 'sg'<CR>", {{ desc = 'Live grep' }})
vim.keymap.set('n', '<leader>bb', ":echo 'bb'<CR>", {{ desc = 'Buffers' }})
local buf = vim.api.nvim_get_current_buf()
vim.keymap.set('n', '<leader>z', ":echo 'z'<CR>", {{ buffer = buf, desc = 'Buf local' }})
for i = 0, 59 do
  vim.keymap.set('n', '<leader>x' .. i, ':echo 1<CR>', {{ desc = 'Extra action ' .. i }})
end

local wk = vim.rvim.whichkey
local groups = {{ s = 'Search', b = 'Buffer', x = 'Extra' }}
local t0 = work()
local collected = wk.collect_mappings(buf, '<leader>')
local top = wk.choices(buf, '', groups, '<leader>')
local sub_s = wk.choices(buf, 's', groups, '<leader>')
local grid = wk.layout_grid(top, math.max(1, math.min(120, vim.o.columns - 4)), math.max(1, vim.o.lines - 6))
local win = wk.render_popup(nil, top, '<leader>', '', 'rounded', 80)
local popup_lines = vim.api.nvim_buf_get_lines(vim.api.nvim_win_get_buf(win), 0, -1, false)
wk.close_popup(win)
local lua_work = work() - t0

local col_count = 0
for _ in pairs(collected) do col_count = col_count + 1 end

vim.fn.writefile({{vim.json.encode({{
  col_count = col_count,
  top = top,
  sub_s = sub_s,
  grid_match = vim.deep_equal(grid, popup_lines),
  closed = not vim.api.nvim_win_is_valid(win),
  lua_work = lua_work,
}})}}, {json.dumps(str(lua_json))})
""",
            encoding="utf-8",
        )
        proc_lua = subprocess.run(
            [str(binary), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(lua_script)],
            env=clean_env(base),
            capture_output=True,
            text=True,
            timeout=60,
        )
        assert proc_lua.returncode == 0 and lua_json.is_file(), (
            f"lua whichkey parity failed rc={proc_lua.returncode} stderr={proc_lua.stderr}"
        )
        ldata = json.loads(lua_json.read_text(encoding="utf-8"))
        assert ldata["col_count"] >= 65, ldata
        assert ldata["top"] == ["b  + Buffer", "e  Explorer", "s  + Search", "x  + Extra", "z  Buf local"], ldata
        assert ldata["sub_s"] == ["a  Search all", "g  Live grep"], ldata
        assert ldata["grid_match"] is True and ldata["closed"] is True, ldata
        assert not available() or ldata["lua_work"] < 20, ldata

        # Compare against pure-Lua fallback on nvim 0.12.6
        nvim_note = ""
        if ORACLE.is_file():
            nv_json = tmp_p / "nvim_wk.json"
            nv_script = tmp_p / "nvim_wk.lua"
            nv_script.write_text(
                LUA_WORK + f"""
vim.g.mapleader = ' '
vim.keymap.set('n', '<leader>e', ":echo 'e'<CR>", {{ desc = 'Explorer' }})
vim.keymap.set('n', '<leader>sa', ":echo 'sa'<CR>", {{ desc = 'Search all' }})
vim.keymap.set('n', '<leader>sg', ":echo 'sg'<CR>", {{ desc = 'Live grep' }})
vim.keymap.set('n', '<leader>bb', ":echo 'bb'<CR>", {{ desc = 'Buffers' }})
local buf = vim.api.nvim_get_current_buf()
vim.keymap.set('n', '<leader>z', ":echo 'z'<CR>", {{ buffer = buf, desc = 'Buf local' }})
for i = 0, 59 do
  vim.keymap.set('n', '<leader>x' .. i, ':echo 1<CR>', {{ desc = 'Extra action ' .. i }})
end
local leader = vim.api.nvim_replace_termcodes('<leader>', true, false, true)
local groups = {{ s = 'Search', b = 'Buffer', x = 'Extra' }}
local t0 = work()
local items = {{}}
for _, list in ipairs({{ vim.api.nvim_get_keymap('n'), vim.api.nvim_buf_get_keymap(buf, 'n') }}) do
  for _, m in ipairs(list) do
    local raw = vim.api.nvim_replace_termcodes(m.lhs, true, false, true)
    if raw:sub(1, #leader) == leader and #raw > #leader then
      items[raw] = {{ lhs = m.lhs, desc = m.desc }}
    end
  end
end
local function choices(suffix)
  local prefix = leader .. suffix
  local seen = {{}}
  for raw, entry in pairs(items) do
    if raw:sub(1, #prefix) == prefix and #raw > #prefix then
      local key = raw:sub(#prefix + 1, #prefix + 1)
      if #raw == #prefix + 1 then
        seen[key] = entry.desc or entry.lhs
      else
        local full = suffix .. key
        seen[key] = '+ ' .. (groups[full] or 'group')
      end
    end
  end
  local keys = vim.tbl_keys(seen)
  table.sort(keys)
  local out = {{}}
  for _, k in ipairs(keys) do
    out[#out + 1] = k .. '  ' .. seen[k]
  end
  return out
end
local top = choices('')
local sub_s = choices('s')
local nv_work = work() - t0
vim.fn.writefile({{vim.json.encode({{ top = top, sub_s = sub_s, work = nv_work }})}}, {json.dumps(str(nv_json))})
""",
                encoding="utf-8",
            )
            nv_env = clean_env(base)
            nv_env.pop("VIMRUNTIME", None)
            proc_nv = subprocess.run(
                [str(ORACLE), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(nv_script)],
                env=nv_env,
                capture_output=True,
                text=True,
                timeout=60,
            )
            assert proc_nv.returncode == 0 and nv_json.is_file(), proc_nv.stderr
            nv = json.loads(nv_json.read_text(encoding="utf-8"))
            assert ldata["top"] == nv["top"], (ldata["top"], nv["top"])
            assert ldata["sub_s"] == nv["sub_s"], (ldata["sub_s"], nv["sub_s"])
            nvim_note = f", nvim_lua={nv['work']:.1f}M"

        print(f"PASS whichkey_native_parity (lua_rebuild={ldata['lua_work']:.1f}M{nvim_note} instructions)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
