#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim._watch: FileChangeType, `watch` live events + cancel, ENOENT no-op cancel,
`watchdirs` debounced nested events + cancel, `inotify` export, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import binaries, report, run_probe  # noqa: E402

PROBE = r"""
local watch = require("vim._watch")
local root = vim.fn.getcwd()
local watch_dir, sub_dir = root .. "/watched", root .. "/watched/sub"
-- libuv starts its macOS FSEvents stream after start() returns, so a write made right after watch()
-- can fall before the stream begins; official Neovim loses it too (16 of 900). A watcher is armed once
-- it reports one event, and from then on every write must arrive. The arming write is repeated only
-- after a quiet period longer than the watchdirs debounce, which each new event restarts.
local BOUND_MS, QUIET_MS = 20000, 500
local function watch_write(start, dir, name)
  local events = {}
  local cancel = start(function(p, ct) events[#events + 1] = { path = p, change_type = ct } end)
  local function saw(prefix)
    for _, e in ipairs(events) do
      if type(e.path) == "string" and vim.startswith(e.path, prefix) then return true end
    end
    return false
  end
  local armed = false
  for i = 1, BOUND_MS / QUIET_MS do
    vim.fn.writefile({ "arm" }, ("%s/arm-%s-%d"):format(dir, name, i))
    armed = vim.wait(QUIET_MS, function() return saw(dir .. "/arm-" .. name) end, 10)
    if armed then break end
  end
  vim.fn.writefile({ "hello" }, dir .. "/" .. name)
  local seen = armed and vim.wait(BOUND_MS, function() return saw(dir .. "/" .. name) end, 10)
  cancel()
  return { armed = armed, seen = seen }
end
local r = { enum = watch.FileChangeType }
local enoent_cancel = watch.watch(root .. "/does_not_exist", {}, function() end)
r.enoent_cancel_fn = type(enoent_cancel) == "function"
r.enoent_cancel_ok = pcall(enoent_cancel)
r.watch = watch_write(function(cb) return watch.watch(watch_dir, {}, cb) end, watch_dir, "ping.txt")
r.watchdirs = watch_write(function(cb)
  return watch.watchdirs(watch_dir, { debounce = 50 }, cb)
end, sub_dir, "nested.txt")
r.inotify_fn = type(watch.inotify) == "function"
vim.fn.writefile({ vim.json.encode(r) }, vim.env.PARITY_RESULT)
"""


def main() -> int:
    name = Path(__file__).stem
    results = []
    for binary in binaries(name):
        with tempfile.TemporaryDirectory(prefix="watch-parity-") as td:
            root = Path(td).resolve()
            (root / "watched/sub").mkdir(parents=True)
            results.append(run_probe(binary, PROBE, cwd=root, timeout=120))
    got, ref = results
    delivered = {"armed": True, "seen": True}
    bad = [] if got["watch"] == got["watchdirs"] == delivered else [f"rvim missed watch events: {got}"]
    return report(name, got, ref, extra_failures=bad)


if __name__ == "__main__":
    raise SystemExit(main())
