#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.opt_local/opt_global/go, vim.t, vim.v, vim.fs.abspath/ext/relpath/rm and
vim.ui.clipboard.osc52 copy/paste, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import binaries, report, run_probe  # noqa: E402

PROBE = r"""
local root = vim.fn.getcwd()
-- Each editor runs in its own temp dir (also its HOME): compare relative paths.
local function rel(v)
  return type(v) == "string" and (v:gsub(vim.pesc(root), "<ROOT>")) or v
end
local r = {}
vim.opt_global.tabstop = 4
r.opt_global_get = vim.opt_global.tabstop:get()
vim.opt_local.tabstop = 2
r.opt_local_get = vim.opt_local.tabstop:get()
r.opt_local_keeps_global = vim.opt_global.tabstop:get()
r.bo_tabstop = vim.bo.tabstop
vim.go.shiftwidth = 5
r.go_get = vim.go.shiftwidth
r.o_shiftwidth = vim.o.shiftwidth
vim.t.pb_key = "hello"
r.t_get = vim.t.pb_key
vim.t.pb_key = nil
r.t_del = vim.t.pb_key == nil
vim.v.errmsg = "lua-err"
r.v_errmsg = vim.v.errmsg
-- v:progname is the invoked binary's name ("rvim" vs "nvim"): only check it is set.
r.v_progname_set = type(vim.v.progname) == "string" and #vim.v.progname > 0
r.abspath, r.ext, r.relpath = {}, {}, {}
for _, p in ipairs({"foo/bar", ".", "/abs/path/./a", "~/sub/file.txt", "~"}) do
  r.abspath[p] = rel(vim.fs.abspath(p))
end
for _, f in ipairs({"archive.tar.gz", "~/.git", "plugin/myplug.lua", "noext"}) do
  r.ext[f] = vim.fs.ext(f) or vim.NIL
end
for i, pair in ipairs({{"/var", "/var/lib"}, {"/var", "/var"}, {"/var", "/usr/bin"}, {"/", "/usr/local/bin"}}) do
  r.relpath[i] = vim.fs.relpath(pair[1], pair[2]) or vim.NIL
end
local f = root .. "/rm.txt"
vim.fn.writefile({"a"}, f)
vim.fs.rm(f)
r.fs_rm_file = vim.uv.fs_lstat(f) == nil
local d = root .. "/rm_dir"
vim.fn.mkdir(d .. "/sub", "p")
vim.fn.writefile({"x"}, d .. "/sub/f.txt")
r.fs_rm_dir_no_recursive_ok = pcall(vim.fs.rm, d)
vim.fs.rm(d, { recursive = true })
r.fs_rm_dir_recursive = vim.uv.fs_lstat(d) == nil
r.fs_rm_force_missing_ok = pcall(vim.fs.rm, root .. "/nonexistent", { force = true })
r.fs_rm_missing_ok = pcall(vim.fs.rm, root .. "/nonexistent")
local osc52 = require("vim.ui.clipboard.osc52")
local copy, paste = osc52.copy("+"), osc52.paste("+")
r.osc52_copy_fn = type(copy) == "function"
r.osc52_paste_fn = type(paste) == "function"
r.osc52_copy_exec = pcall(copy, {"hello", "world"})
vim.fn.writefile({ vim.json.encode(r) }, vim.env.PARITY_RESULT)
"""


def main() -> int:
    name = Path(__file__).stem
    results = []
    for binary in binaries(name):
        with tempfile.TemporaryDirectory(prefix="opt-fs-ui-parity-") as td:
            root = Path(td).resolve()
            results.append(run_probe(binary, PROBE, cwd=root, env={"HOME": str(root), "LC_ALL": "C"}))
    got, ref = results
    bad = [] if got["abspath"].get("~") == "<ROOT>" and got["fs_rm_file"] else [f"rvim: {got}"]
    return report(name, got, ref, extra_failures=bad)


if __name__ == "__main__":
    raise SystemExit(main())
