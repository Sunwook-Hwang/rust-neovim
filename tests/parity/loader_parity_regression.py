#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.loader: `path`, `find` (paths, rtp=false, all, nested, "*", missing), `reset(path)`
after a new module appears, `enable(true/false)` state, bytecode cache creation and
invalidation, and `loadfile` with an env, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import binaries, report, run_probe  # noqa: E402

PROBE = r"""
local root = vim.fn.getcwd()
local p1, p2 = root .. "/pkg1", root .. "/pkg2"
local cache = vim.fn.stdpath("cache")
-- Each editor runs in its own copy of the tree and cache dir: compare relative paths.
local function rel(s)
  return (s:gsub(vim.pesc(root), "<ROOT>"):gsub(vim.pesc(cache), "<CACHE>"))
end
local function norm(res)
  local out = {}
  for _, item in ipairs(res) do out[#out + 1] = { modname = item.modname, modpath = rel(item.modpath) } end
  table.sort(out, function(a, b) return a.modpath < b.modpath end)
  return out
end
local out = { path = rel(vim.loader.path) }
out.alpha = norm(vim.loader.find("alpha", { rtp = false, paths = { p1, p2 } }))
out.sub = norm(vim.loader.find("alpha.sub", { rtp = false, paths = { p1, p2 } }))
out.beta_one = norm(vim.loader.find("beta", { rtp = false, paths = { p1, p2 } }))
out.beta_all = norm(vim.loader.find("beta", { rtp = false, paths = { p1, p2 }, all = true }))
out.star = norm(vim.loader.find("*", { rtp = false, paths = { p1 }, all = true }))
out.missing = norm(vim.loader.find("nope", { rtp = false, paths = { p1, p2 } }))
vim.fn.writefile({ "return 5" }, p1 .. "/lua/gamma.lua")
vim.loader.reset(p1)
out.gamma = norm(vim.loader.find("gamma", { rtp = false, paths = { p1 } }))

local original_loaders = vim.list_extend({}, package.loaders)
local original_loadfile = loadfile
local function state()
  local changed = #original_loaders ~= #package.loaders
  for i, loader in ipairs(original_loaders) do
    if loader ~= package.loaders[i] then changed = true end
  end
  return { vim.loader.enabled, changed, loadfile ~= original_loadfile }
end
vim.loader.enable(true)
out.enable1 = state()
vim.loader.enable(true)
out.enable_again_same = vim.deep_equal(state(), out.enable1)
vim.opt.runtimepath:prepend(p1)
out.require_gamma = require("gamma")
out.cache_entries = #vim.fn.glob(vim.loader.path .. "/**/*.luac", false, true) > 0
local file = p1 .. "/lua/gamma.lua"
out.loadfile_before = loadfile(file)()
vim.fn.writefile({ "return 42" }, file)
out.loadfile_after_edit = loadfile(file)()
package.loaded.gamma = nil
out.require_after_edit = require("gamma")
vim.fn.writefile({ "return marker" }, p1 .. "/lua/loader_env.lua")
out.loadfile_env = loadfile(p1 .. "/lua/loader_env.lua", "t", { marker = 7 })()
original_loaders = vim.list_extend({}, package.loaders)
vim.loader.enable(false)
out.enable2 = state()
vim.fn.writefile({ vim.json.encode(out) }, vim.env.PARITY_RESULT)
"""

EXPECTED = {"require_gamma": 5, "cache_entries": True, "loadfile_before": 5,
            "loadfile_after_edit": 42, "require_after_edit": 42, "loadfile_env": 7}


def make_tree(root: Path) -> None:
    (root / "pkg1/lua/alpha").mkdir(parents=True)
    (root / "pkg1/lua/alpha/init.lua").write_text("return 1\n")
    (root / "pkg1/lua/alpha/sub.lua").write_text("return 2\n")
    (root / "pkg1/lua/beta.lua").write_text("return 3\n")
    (root / "pkg2/lua").mkdir(parents=True)
    (root / "pkg2/lua/beta.lua").write_text("return 4\n")


def main() -> int:
    name = Path(__file__).stem
    rvim, nvim = binaries(name)
    results = []
    for binary in (rvim, nvim):
        with tempfile.TemporaryDirectory(prefix="loader-parity-") as td:
            root = Path(td).resolve()
            make_tree(root)
            results.append(run_probe(binary, PROBE, cwd=root))
    got, ref = results
    bad = [f"{k}: expected {v!r}, got {got.get(k)!r}" for k, v in EXPECTED.items() if got.get(k) != v]
    return report(name, got, ref, extra_failures=bad)


if __name__ == "__main__":
    raise SystemExit(main())
