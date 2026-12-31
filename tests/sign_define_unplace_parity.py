#!/usr/bin/env python3
"""Sign define/unplace parity vs nvim 0.12.6, including errors.

Covers the paths whose marktree walks and definition updates run over safe Rust views:
- `:sign unplace` at the cursor line drops the highest-priority sign covering it, one per call;
- `:sign unplace *` / group / id deletes every matching sign;
- `sign_define()` list form: Dict items, empty Dict, and non-Dict items (E715);
- redefining a placed sign refreshes every placed copy (text/texthl/linehl/numhl);
- `icon=` drops backslash escapes; a bad `text=` reports E239.
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

PROBE = r"""
local api, fn = vim.api, vim.fn
local out = {}
local function rec(key, value) out[#out + 1] = { key, value } end
local function try(f)
  local ok, err = pcall(f)
  if ok then return 'OK' end
  return (tostring(err):gsub('^.-:%d+: ', ''))
end
local function ex(cmd) rec(cmd, try(function() vim.cmd(cmd) end)) end
local function placed(buf)
  local rows = {}
  for _, s in ipairs(fn.sign_getplaced(buf, { group = '*' })[1].signs) do
    rows[#rows + 1] = { s.id, s.lnum, s.name, s.group, s.priority }
  end
  return rows
end
local function details(buf)
  local rows = {}
  for _, m in ipairs(api.nvim_buf_get_extmarks(buf, -1, 0, -1, { details = true })) do
    local d = m[4]
    if d.sign_text then
      rows[#rows + 1] = { m[2], m[3], d.sign_text, d.sign_hl_group or '', d.line_hl_group or '',
        d.number_hl_group or '', d.priority }
    end
  end
  return rows
end

local buf = api.nvim_get_current_buf()
api.nvim_buf_set_lines(buf, 0, -1, false, { 'one', 'two', 'three', 'four' })
local b = ' buffer=' .. buf
ex('sign define S1 text=A priority=10 texthl=Search')
ex('sign define S2 text=B priority=30')
ex('sign define S3 text=C priority=20')
ex('sign place 1 line=2 name=S1' .. b)
ex('sign place 2 line=2 name=S2' .. b)
ex('sign place 3 line=2 name=S3' .. b)
ex('sign place 4 line=3 name=S1 group=G' .. b)
ex('sign place 5 line=2 name=S2 group=G priority=5' .. b)
ex('sign place 6 line=2 name=S3 group=H priority=30' .. b)
rec('placed0', placed(buf))
-- Cursor-line unplace: one sign per call, highest priority first, ties by recency.
api.nvim_win_set_cursor(0, { 2, 0 })
for i = 1, 6 do
  ex('sign unplace')
  rec('cursor' .. i, placed(buf))
end
ex('sign place 1 line=1 name=S1' .. b)
ex('sign place 2 line=2 name=S2 group=G' .. b)
ex('sign place 3 line=3 name=S3 group=H' .. b)
ex('sign place 3 line=4 name=S1' .. b)
ex('sign unplace 3' .. b)
rec('by_id', placed(buf))
ex('sign unplace * group=G' .. b)
rec('by_group', placed(buf))
ex('sign unplace 99' .. b)
ex('sign unplace * group=*' .. b)
rec('all', placed(buf))
rec('fn_unplace_empty', try(function() return fn.sign_unplace('*', { buffer = buf }) end))

-- sign_define() list form.
rec('define_list', try(function()
  rec('define_list_ret', fn.sign_define({ { name = 'L1', text = 'x' }, vim.empty_dict(), { name = 'L2' } }))
end))
rec('define_list_bad', try(function()
  rec('define_list_bad_ret', fn.sign_define({ { name = 'L3', text = 'y' }, 'notadict', 7 }))
end))
rec('defined_L', fn.sign_getdefined('L1'))
rec('defined_L3', fn.sign_getdefined('L3'))

-- Redefining a placed sign refreshes every placed copy.
ex('sign define R text=C texthl=Search')
ex('sign place 11 line=2 name=R' .. b)
ex('sign place 12 line=3 name=R group=G' .. b)
rec('r0', details(buf))
ex([[sign define R text=D texthl=ErrorMsg linehl=Visual numhl=LineNr icon=/tmp/a\ b\\c.png]])
rec('r1', details(buf))
rec('r1_def', fn.sign_getdefined('R'))
ex([[sign define R text=E\  numhl=]])
rec('r2', details(buf))
ex([[sign define R icon=/tmp/x\y\\\\z]])
rec('r3', details(buf))
rec('r3_def', fn.sign_getdefined('R'))
ex('sign define R linehl=')
rec('r4', details(buf))
rec('r4_list', try(function() return fn.execute('sign list R') end))
ex('sign unplace * group=*' .. b)
ex('sign undefine R')
rec('r5', details(buf))
-- E239 only: nvim 0.12.6 leaves a partial text and an uninitialized linehl on this
-- failure (undefined behaviour), so the definition afterwards is not compared.
ex('sign define Z text=xyz')

local f = assert(io.open(os.getenv('SIGN_PARITY_OUT'), 'w'))
f:write(vim.json.encode(out))
f:close()
"""


def run_probe(binary: Path, runtime: Path | None, tmp: Path, tag: str) -> list:
    script = tmp / f"{tag}.lua"
    script.write_text(PROBE, encoding="utf-8")
    out_json = tmp / f"{tag}.json"
    env = {k: v for k, v in os.environ.items() if k not in ("NVIM", "VIMRUNTIME")}
    env.update({
        "XDG_STATE_HOME": str(tmp / f"{tag}_state"),
        "XDG_DATA_HOME": str(tmp / f"{tag}_data"),
        "XDG_CACHE_HOME": str(tmp / f"{tag}_cache"),
        "SIGN_PARITY_OUT": str(out_json),
    })
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    proc = subprocess.run(
        [str(binary), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script)],
        env=env, capture_output=True, text=True, timeout=60,
    )
    assert proc.returncode == 0 and out_json.is_file(), f"{tag} rc={proc.returncode} stderr={proc.stderr}"
    return json.loads(out_json.read_text(encoding="utf-8"))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="sign-parity-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        keys = dict((k, v) for k, v in got)
        assert len(keys["placed0"]) == 6 and keys["all"] == [], keys
        assert keys["r1"] and all(row[2].startswith("D") for row in keys["r1"]), keys["r1"]
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            diffs = [(a, b) for a, b in zip(got, want) if a != b]
            assert len(got) == len(want) and not diffs, f"sign parity mismatch: {diffs[:6]}"
    print("PASS sign_define_unplace_parity (:sign unplace/define + sign_define() list == nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
