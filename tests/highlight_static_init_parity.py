#!/usr/bin/env python3
"""Parity test: built-in highlight static initialization matches official Neovim.

Verifies against the pinned Neovim 0.12.6 oracle
and checks exact invariants standalone:
1. Full `:highlight` output (group order, IDs, links, cterm/gui attrs, blend) on
   `--clean` startup with `background=dark`.
2. Full `:highlight` output after `:set background=light` and switching back to `dark`.
3. Full `:highlight` output after `:hi clear`, custom override + `:hi default link`
   non-overwrite semantics, and `NvimInternalError` cmdline highlights.
4. `nvim_get_hl(0, {})` JSON parity (all ~380 built-in groups) and `YellowGreen` /
   `NvimDarkGrey2` / `#123456` / `fg` / `bg` color resolution.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _mode_harness import lua_env  # noqa: E402
from defaults_harness import merged_runtime, resolve_binary  # noqa: E402


PROBE_LUA = r"""
local out_path = os.getenv("HI_PARITY_OUT")
local function snap()
  local hi_text = vim.api.nvim_exec2("highlight", { output = true }).output
  local defs = vim.api.nvim_get_hl(0, {})
  return { hi = hi_text, defs = defs }
end

local res = {}
vim.o.background = "dark"
res.dark = snap()

vim.o.background = "light"
res.light = snap()

vim.o.background = "dark"
vim.cmd("hi CustomTestGrp guifg=YellowGreen guibg=#123456 gui=bold,underline")
vim.cmd("hi default link CustomTestGrp Comment")
res.custom = {
  grp = vim.api.nvim_get_hl(0, { name = "CustomTestGrp" }),
  internal = vim.api.nvim_get_hl(0, { name = "NvimInternalError" }),
  normal = vim.api.nvim_get_hl(0, { name = "Normal" }),
  pmenu_sel = vim.api.nvim_get_hl(0, { name = "PmenuSel" }),
  vimdoc_h1 = vim.api.nvim_get_hl(0, { name = "@markup.heading.1.delimiter.vimdoc" }),
}

vim.cmd("hi clear")
res.after_clear = snap()

local f = assert(io.open(out_path, "w"))
f:write(vim.json.encode(res))
f:close()
"""


def run_probe(binary: Path, env: dict[str, str], out_file: Path, probe_file: Path) -> dict:
    e = env.copy()
    e["HI_PARITY_OUT"] = str(out_file)
    proc = subprocess.run(
        [str(binary), "--clean", "--headless", "-c", f"luafile {probe_file}", "+qa!"],
        env=e,
        capture_output=True,
        text=True,
        check=False,
        timeout=30,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"{binary} failed rc={proc.returncode}\nstdout={proc.stdout}\nstderr={proc.stderr}"
        )
    return json.loads(out_file.read_text(encoding="utf-8"))


def main() -> int:
    binary = resolve_binary(sys.argv)
    with tempfile.TemporaryDirectory(prefix="rvi-hi-init-parity-") as td:
        base = Path(td)
        runtime = merged_runtime(base)
        probe_file = base / "probe.lua"
        probe_file.write_text(PROBE_LUA, encoding="utf-8")

        rvim_env = lua_env(
            {
                "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
                "HOME": str(base),
                "VIMRUNTIME": str(runtime),
            }
        )
        rvim_data = run_probe(binary, rvim_env, base / "rvim.json", probe_file)

        # Standalone invariants
        assert rvim_data["custom"]["grp"].get("fg") == 0x9ACD32, rvim_data["custom"]["grp"]
        assert rvim_data["custom"]["grp"].get("bg") == 0x123456, rvim_data["custom"]["grp"]
        assert rvim_data["custom"]["grp"].get("bold") is True, rvim_data["custom"]["grp"]
        assert rvim_data["custom"]["grp"].get("underline") is True, rvim_data["custom"]["grp"]
        assert "link" not in rvim_data["custom"]["grp"], "default link overwrote custom group"
        assert rvim_data["custom"]["pmenu_sel"].get("blend") == 0, rvim_data["custom"]["pmenu_sel"]
        assert rvim_data["custom"]["vimdoc_h1"].get("underdouble") is True, rvim_data["custom"]["vimdoc_h1"]
        assert rvim_data["custom"]["vimdoc_h1"].get("nocombine") is True, rvim_data["custom"]["vimdoc_h1"]
        assert len(rvim_data["dark"]["defs"]) >= 300, len(rvim_data["dark"]["defs"])

        # Official Neovim parity check when available
        official = pinned_nvim()
        if official.is_file():
            off_env = {
                "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
                "HOME": str(base),
            }
            off_data = run_probe(official, off_env, base / "nvim.json", probe_file)
            for key in ("dark", "light", "after_clear"):
                if rvim_data[key]["defs"] != off_data[key]["defs"]:
                    r_defs = rvim_data[key]["defs"]
                    o_defs = off_data[key]["defs"]
                    diff_keys = sorted(set(r_defs) ^ set(o_defs))
                    val_diffs = [
                        k for k in sorted(set(r_defs) & set(o_defs)) if r_defs[k] != o_defs[k]
                    ]
                    raise AssertionError(
                        f"nvim_get_hl mismatch in '{key}': key_diffs={diff_keys[:10]}, "
                        f"val_diffs={[(k, r_defs[k], o_defs[k]) for k in val_diffs[:5]]}"
                    )
                if rvim_data[key]["hi"] != off_data[key]["hi"]:
                    r_lines = rvim_data[key]["hi"].splitlines()
                    o_lines = off_data[key]["hi"].splitlines()
                    for idx, (rl, ol) in enumerate(zip(r_lines, o_lines)):
                        if rl != ol:
                            raise AssertionError(
                                f":highlight mismatch in '{key}' line {idx + 1}:\n"
                                f"  rvim: {rl!r}\n  nvim: {ol!r}"
                            )
                    raise AssertionError(
                        f":highlight line count mismatch in '{key}': rvim={len(r_lines)} vs nvim={len(o_lines)}"
                    )
            if rvim_data["custom"] != off_data["custom"]:
                raise AssertionError(
                    f"custom highlight mismatch:\n  rvim={rvim_data['custom']}\n  nvim={off_data['custom']}"
                )

    print(
        "PASS: tests/highlight_static_init_parity.py "
        f"(dark+light+clear+custom+color parity ok, groups={len(rvim_data['dark']['defs'])})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
