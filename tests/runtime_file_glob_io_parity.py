#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for runtime file / glob path expansion (d_type, symlinks, dotfiles, wildignore, icase, recursive **)."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def setup_fixture(root: Path) -> tuple[Path, Path, Path]:
    rtp1 = root / "rtp1"
    rtp2 = root / "rtp2"
    noread = root / "rtp_noread"
    (rtp1 / "lua" / "sub").mkdir(parents=True)
    (rtp2 / "lua").mkdir(parents=True)
    (noread / "lua").mkdir(parents=True)

    (rtp1 / "lua" / "alpha.lua").write_text("-- a\n")
    (rtp1 / "lua" / "beta.lua").write_text("-- b\n")
    (rtp1 / "lua" / "UPPER.LUA").write_text("-- u\n")
    (rtp1 / "lua" / ".hidden.lua").write_text("-- h\n")
    (rtp1 / "lua" / "한글.lua").write_text("-- k\n")
    (rtp1 / "lua" / "café.lua").write_text("-- c\n")
    (rtp1 / "lua" / "a1.lua").write_text("-- a1\n")
    (rtp1 / "lua" / "b2.lua").write_text("-- b2\n")
    (rtp1 / "lua" / "skip.bak").write_text("-- bak\n")
    (rtp1 / "lua" / "sub" / "nested.lua").write_text("-- n\n")
    (rtp2 / "lua" / "gamma.lua").write_text("-- g\n")
    (noread / "lua" / "secret.lua").write_text("-- s\n")

    os.symlink(rtp1 / "lua" / "alpha.lua", rtp1 / "lua" / "link_ok.lua")
    os.symlink(rtp1 / "lua" / "does_not_exist.lua", rtp1 / "lua" / "link_broken.lua")
    os.symlink(rtp1 / "lua" / "sub", rtp1 / "lua" / "link_dir")
    os.chmod(noread / "lua", 0o000)
    return rtp1, rtp2, noread


def run_probe(binary: Path, runtime: Path | None, tmp: Path, root: Path, rtp1: Path, rtp2: Path, noread: Path, tag: str) -> dict:
    out_json = tmp / f"{tag}.json"
    script = tmp / f"{tag}.lua"
    rtp_str = ",".join([str(rtp1), str(root / "missing_rtp"), str(noread), str(rtp2)])
    script.write_text(
        f"""
local api = vim.api
local fn = vim.fn
local root = {json.dumps(str(root))}
vim.o.rtp = {json.dumps(rtp_str)}

local function norm(list)
  local out = {{}}
  for i, p in ipairs(list) do
    out[i] = p:gsub('^' .. vim.pesc(root), '<ROOT>')
  end
  return out
end

local r_all = norm(api.nvim_get_runtime_file('lua/*.lua', true))
local r_one = norm(api.nvim_get_runtime_file('lua/*.lua', false))
local r_prefix = norm(api.nvim_get_runtime_file('lua/al*.lua', true))
local r_dot = norm(api.nvim_get_runtime_file('lua/.*.lua', true))
local r_rec = norm(api.nvim_get_runtime_file('lua/**/*.lua', true))
local r_qmark = norm(api.nvim_get_runtime_file('lua/????.lua', true))
local r_bracket = norm(api.nvim_get_runtime_file('lua/[ab][12].lua', true))
local r_dirs = norm(fn.globpath(vim.o.rtp, 'lua/*', false, true))
local r_alllinks = norm(fn.glob(root .. '/rtp1/lua/*.lua', false, true, true))

-- Duplicate rtp entries: verify exact ordering & deduplication parity
local saved_rtp = vim.o.rtp
vim.o.rtp = saved_rtp .. ',' .. {json.dumps(str(rtp1))}
local r_dup_rtp = norm(api.nvim_get_runtime_file('lua/*.lua', true))
vim.o.rtp = saved_rtp

vim.o.wildignore = '*beta*'
local r_wig = norm(api.nvim_get_runtime_file('lua/*.lua', true))
vim.o.wildignore = ''

vim.o.wildignorecase = true
local r_wic = norm(api.nvim_get_runtime_file('lua/*.lua', true))
vim.o.wildignorecase = false

local out = {{
  r_all = r_all,
  r_one = r_one,
  r_prefix = r_prefix,
  r_dot = r_dot,
  r_rec = r_rec,
  r_qmark = r_qmark,
  r_bracket = r_bracket,
  r_dup_rtp = r_dup_rtp,
  r_dirs = r_dirs,
  r_alllinks = r_alllinks,
  r_wig = r_wig,
  r_wic = r_wic,
}}
fn.writefile({{vim.json.encode(out)}}, {json.dumps(str(out_json))})
""",
        encoding="utf-8",
    )
    env = {k: v for k, v in os.environ.items() if k not in ("NVIM", "VIMRUNTIME")}
    env.update({
        "XDG_STATE_HOME": str(tmp / f"{tag}_state"),
        "XDG_DATA_HOME": str(tmp / f"{tag}_data"),
        "XDG_CACHE_HOME": str(tmp / f"{tag}_cache"),
        "TERM": "xterm-256color",
    })
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    proc = subprocess.run(
        [str(binary), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script)],
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert proc.returncode == 0 and out_json.is_file(), (
        f"{tag} failed rc={proc.returncode} stderr={proc.stderr}"
    )
    return json.loads(out_json.read_text(encoding="utf-8"))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    with tempfile.TemporaryDirectory(prefix="rtfile-glob-io-") as td:
        tmp = Path(td)
        fx = tmp / "fx"
        rtp1, rtp2, noread = setup_fixture(fx)
        try:
            got = run_probe(binary, ROOT / "runtime", tmp, fx, rtp1, rtp2, noread, "rvim")
            assert "<ROOT>/rtp1/lua/link_ok.lua" in got["r_all"], got["r_all"]
            assert "<ROOT>/rtp1/lua/link_broken.lua" not in got["r_all"], got["r_all"]
            assert "<ROOT>/rtp1/lua/link_broken.lua" in got["r_alllinks"], got["r_alllinks"]
            assert "<ROOT>/rtp1/lua/.hidden.lua" not in got["r_all"], got["r_all"]
            assert "<ROOT>/rtp1/lua/.hidden.lua" in got["r_dot"], got["r_dot"]
            assert "<ROOT>/rtp1/lua/한글.lua" in got["r_all"], got["r_all"]
            if ORACLE.is_file():
                want = run_probe(ORACLE, None, tmp, fx, rtp1, rtp2, noread, "nvim")
                assert got == want, f"runtime_file_glob_io parity mismatch:\ngot={got}\nwant={want}"
                print("PASS runtime_file_glob_io_parity (exact match with nvim 0.12.6)")
            else:
                print("PASS runtime_file_glob_io_parity (oracle not installed; rvim invariants only)")
        finally:
            os.chmod(noread / "lua", 0o755)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
