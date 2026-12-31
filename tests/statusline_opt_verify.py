"""Verify statusline W2#20 scratch buffers + t2#5 deferred actual_curbuf/curwin unlet parity vs C baseline."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/reovim/bin/nvim"
RUNTIME = ROOT / "runtime"

LUA_PROBE = r"""
local out = {}

local function eval_case(stl, setup)
  vim.v.errmsg = ""
  if setup then setup() end
  local ok, res = pcall(vim.api.nvim_eval_statusline, stl, { highlights = true, maxwidth = 120 })
  local exists_buf = vim.fn.exists("g:actual_curbuf")
  local exists_win = vim.fn.exists("g:actual_curwin")
  local val_buf = exists_buf == 1 and tostring(vim.g.actual_curbuf) or "<unset>"
  pcall(vim.cmd, "silent! unlockvar g: | silent! unlockvar g:actual_curbuf | silent! unlet! g:actual_curbuf")
  pcall(vim.cmd, "silent! unlockvar g:actual_curwin | silent! unlet! g:actual_curwin")
  return {
    ok = ok,
    str = ok and res.str or tostring(res),
    width = ok and res.width or -1,
    hl_count = ok and #res.highlights or -1,
    errmsg = vim.v.errmsg,
    exists = { exists_buf, exists_win },
    val_buf = val_buf,
  }
end

-- 1. Multi-item %{} + highlights + %{%} reevaluation
out.multi_hl = eval_case(
  "%#StatusLine# %{g:actual_curbuf} %#WarningMsg# %{g:actual_curwin} %#Title# %{line('.')} %#Normal# %{%'%{g:actual_curbuf}:%{g:actual_curwin}'%} %= %l,%c"
)

-- 2. User mutating g:actual_curbuf / g:actual_curwin between items
out.mutate_between = eval_case(
  "%{execute('let g:actual_curbuf=999 | let g:actual_curwin=888')}%{g:actual_curbuf}:%{g:actual_curwin}"
)

-- 3. User unletting g:actual_curbuf inside an item
out.unlet_inside = eval_case(
  "%{execute('unlet g:actual_curbuf')}%{g:actual_curbuf}:%{g:actual_curwin}"
)

-- 4. lockvar cases (must match C baseline 100%)
out.lockvar_1item = eval_case("%{execute('lockvar g:actual_curbuf')}")
out.lockvar_then_read = eval_case("%{execute('lockvar g:actual_curbuf')}%{g:actual_curbuf}")
out.mutate_and_lock = eval_case(
  "%{execute('let g:actual_curbuf=999 | lockvar g:actual_curbuf')}%{g:actual_curbuf}"
)
out.lockvar_then_unlock = eval_case(
  "%{execute('lockvar g:actual_curbuf')}%{execute('unlockvar g:actual_curbuf')}%{g:actual_curbuf}"
)
out.prelocked_curbuf = eval_case(
  "%{g:actual_curbuf}:%{g:actual_curbuf}",
  function() vim.cmd("let g:actual_curbuf = 'PRE' | lockvar g:actual_curbuf") end
)
out.lockvar_g_dict = eval_case("%{execute('lockvar 1 g:')}%{g:actual_curbuf}")
out.lockvar_curwin = eval_case("%{execute('let g:actual_curwin=777 | lockvar g:actual_curwin')}%{g:actual_curwin}")

-- 5. Dict watcher on g: (must observe exact same set/unlet events as C)
vim.cmd([[
  let g:watch_events = []
  function! g:StlWatchCb(d, k, z) abort
    call add(g:watch_events, [a:k, has_key(a:z, 'new'), has_key(a:z, 'old')])
  endfunction
  call dictwatcheradd(g:, 'actual_curbuf', 'g:StlWatchCb')
]])
local watch_res = eval_case("%{g:actual_curbuf}:%{g:actual_curbuf}:%{g:actual_curbuf}")
vim.cmd("call dictwatcherdel(g:, 'actual_curbuf', 'g:StlWatchCb')")
out.dict_watcher = { str = watch_res.str, events = vim.g.watch_events }

-- 6. Nested nvim_eval_statusline inside %{}
vim.g.StlNested = function()
  local inner = vim.api.nvim_eval_statusline("%{g:actual_curbuf}:%{g:actual_curwin}", {})
  return inner.str .. "|after=" .. tostring(vim.fn.exists("g:actual_curbuf"))
end
out.nested_eval = eval_case("%{v:lua.vim.g.StlNested()}|%{g:actual_curbuf}")

-- 7. Error cases (undefined var, unclosed %{)
out.err_undef = eval_case("%{nonexistent_stl_var_xyz}%{g:actual_curbuf}")
out.err_unclosed = eval_case("%{g:actual_curbuf}%{unclosed")

-- 8. Live redrawstatus / winbar / tabline (exercises reovim_win_redr_custom scratch buffers,
--    including self-mutating &statusline inside %{} to verify format copy safety)
vim.o.laststatus = 2
vim.o.showtabline = 2
vim.o.tabline = "%#TabLineSel# %{g:actual_curbuf} %#TabLine# %{g:actual_curwin}"
vim.o.winbar = "%#Title# WB:%{g:actual_curbuf}:%{g:actual_curwin}"
vim.o.statusline = "%#StatusLine# %{g:actual_curbuf} %#WarningMsg# %{execute('let &statusline=\"CHANGED\"')}%{g:actual_curwin}"
vim.cmd("redrawstatus!")
vim.cmd("redrawtabline")
out.redraw_after_self_mutate = {
  stl = vim.o.statusline,
  exists_buf = vim.fn.exists("g:actual_curbuf"),
  exists_win = vim.fn.exists("g:actual_curwin"),
}

vim.fn.writefile({ vim.json.encode(out) }, vim.env.STL_VERIFY_OUT)
"""


def run_probe(nvim_bin: Path, runtime: Path | None) -> dict:
    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = Path(tmpdir)
        probe_path = tmp / "probe.lua"
        out_path = tmp / "out.json"
        probe_path.write_text(LUA_PROBE, encoding="utf-8")
        env = editor_env(nvim_bin)
        env["STL_VERIFY_OUT"] = str(out_path)
        if runtime is not None and runtime.exists():
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run(
            [str(nvim_bin), "--clean", "-u", "NONE", "--headless", "-l", str(probe_path)],
            env=env,
            capture_output=True,
            text=True,
            timeout=30,
        )
        if proc.returncode != 0:
            raise RuntimeError(
                f"{nvim_bin} failed (rc={proc.returncode}):\nstdout: {proc.stdout}\nstderr: {proc.stderr}"
            )
        return json.loads(out_path.read_text(encoding="utf-8"))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", type=Path, default=BIN)
    parser.add_argument("--baseline", type=Path, default=None)
    args = parser.parse_args()

    got = run_probe(args.bin, RUNTIME)
    assert got["mutate_between"]["str"] == "1:1000", got["mutate_between"]
    assert got["mutate_and_lock"]["str"] == "1", got["mutate_and_lock"]
    assert got["prelocked_curbuf"]["str"] == "PRE:1", got["prelocked_curbuf"]
    assert got["redraw_after_self_mutate"] == {
        "stl": "CHANGED",
        "exists_buf": 0,
        "exists_win": 0,
    }, got["redraw_after_self_mutate"]

    if args.baseline is not None:
        exp = run_probe(args.baseline, None)
        for key in sorted(exp.keys()):
            assert got.get(key) == exp[key], (
                f"parity mismatch on {key}:\n  got={got.get(key)}\n  exp={exp[key]}"
            )
        print("statusline_opt_verify: OK (differential parity with baseline)")
    else:
        print("statusline_opt_verify: OK")


if __name__ == "__main__":
    main()
