#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.pack add/get/del/update against a local git repo (no network), rvim vs official Neovim.

Phase 1: `add` from a file:// URL, `get` info (name, src, rev, active, tags), `del` of an
active plugin without force fails. Phase 2 (same XDG dirs, after a new upstream commit):
`update` with force advances the rev, `del` with force removes it.
"""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import binaries, report, run_probe  # noqa: E402

PHASE1 = r"""
vim.pack.add({ vim.env.PACK_SRC }, { confirm = false, load = true })
local info = vim.pack.get({ "demo-plug" }, { info = true })
local del_active_ok = pcall(vim.pack.del, { "demo-plug" })
vim.fn.writefile({ vim.json.encode({
  count = #info,
  name = info[1].spec.name,
  src = info[1].spec.src,
  rev = info[1].rev,
  active = info[1].active,
  has_tag = vim.list_contains(info[1].tags or {}, "v1.0.0"),
  demo_loaded = vim.g.demo_loaded,
  del_active_ok = del_active_ok,
}) }, vim.env.PARITY_RESULT)
"""

PHASE2 = r"""
vim.pack.add({ vim.env.PACK_SRC }, { confirm = false, load = true })
vim.pack.update({ "demo-plug" }, { force = true })
local after_upd = vim.pack.get({ "demo-plug" }, { info = false })
vim.pack.del({ "demo-plug" }, { force = true })
local after_del = vim.pack.get(nil, { info = false })
vim.fn.writefile({ vim.json.encode({
  rev_after_update = after_upd[1].rev,
  count_after_del = #after_del,
}) }, vim.env.PARITY_RESULT)
"""


def git(cwd: Path, *args: str) -> str:
    env = os.environ | {"GIT_AUTHOR_NAME": "Test", "GIT_AUTHOR_EMAIL": "test@example.com",
                        "GIT_COMMITTER_NAME": "Test", "GIT_COMMITTER_EMAIL": "test@example.com"}
    return subprocess.check_output(["git", *args], cwd=cwd, env=env, text=True).strip()


def main() -> int:
    name = Path(__file__).stem
    rvim, nvim = binaries(name)
    with tempfile.TemporaryDirectory(prefix="pack-parity-") as td:
        root = Path(td).resolve()
        origin = root / "demo-plug"
        (origin / "plugin").mkdir(parents=True)
        git(origin, "init", "-q", "-b", "main")
        (origin / "plugin/demo.lua").write_text("vim.g.demo_loaded = 1\n")
        git(origin, "add", ".")
        git(origin, "commit", "-q", "-m", "initial")
        git(origin, "tag", "v1.0.0")
        rev1 = git(origin, "rev-parse", "HEAD")
        env = {"PACK_SRC": f"file://{origin}"}
        homes = {b: root / f"home-{i}" for i, b in enumerate((rvim, nvim))}
        p1 = {b: run_probe(b, PHASE1, env=env, home=h, timeout=60) for b, h in homes.items()}
        (origin / "plugin/demo.lua").write_text("vim.g.demo_loaded = 2\n")
        git(origin, "add", ".")
        git(origin, "commit", "-q", "-m", "second")
        rev2 = git(origin, "rev-parse", "HEAD")
        p2 = {b: run_probe(b, PHASE2, env=env, home=h, timeout=60) for b, h in homes.items()}
    got = {"phase1": p1[rvim], "phase2": p2[rvim]}
    ref = {"phase1": p1[nvim], "phase2": p2[nvim]}
    bad = []
    if got["phase1"]["rev"] != rev1 or got["phase2"] != {"rev_after_update": rev2, "count_after_del": 0}:
        bad.append(f"rvim revs: expected {rev1[:8]} -> {rev2[:8]}, got {got}")
    return report(name, got, ref, extra_failures=bad)


if __name__ == "__main__":
    raise SystemExit(main())
