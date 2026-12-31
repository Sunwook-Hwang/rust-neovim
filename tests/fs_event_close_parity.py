#!/usr/bin/env python3
"""Closing the watch of a folder (`uv.new_fs_event()`) does not hold the editor up, and nothing else changes.

libuv waits in that place until fseventsd has built the stream anew: 20 ms to 2 s on macOS. deps/cmake/PatchLibuv.cmake
takes the wait out. What scripts see must stay as in nvim: no call after the close, other folders go on, a closed
folder can be watched again, and all of it while files are written without a pause.

An fseventsd with too much to do tells a change after seconds, or never. The test measures that first and waits
accordingly; when nothing comes within 30 s it says so and checks only what needs no event.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import threading
from pathlib import Path

from _editor_env import editor_env

SCRIPT = r"""
local root, out = vim.env.WATCH_ROOT, vim.env.WATCH_OUT
local uv = vim.uv
local function watch(name, on)
  local handle = assert(uv.new_fs_event())
  assert(handle:start(root .. '/' .. name, {}, on))
  return handle
end
local function write(name) local f = assert(io.open(root .. '/' .. name, 'w')); f:write(name); f:close() end
local res = {}

-- Another folder goes on, and the closed one is silent.
local kept, closed = {}, 0
local a = watch('a', function(err, file) kept[file or ''] = err == nil end)
vim.wait(300)
local began, late = uv.hrtime(), 0
for i = 1, 3 do
  write('a/probe' .. i)
  if not vim.wait(30000, function() return kept['probe' .. i] end, 5) then late = nil break end
  late = math.max(late, (uv.hrtime() - began) / 1e6)
  began = uv.hrtime()
end
local limit = math.min(60000, 8000 + 10 * (late or 0))
local b = watch('b', function() closed = closed + 1 end)
vim.wait(300)
b:close()
res.closing = b:is_closing()
closed = 0
write('b/late')
write('a/one')
res.other_goes_on = late and vim.wait(limit, function() return kept.one end, 10)
vim.wait(200)
res.silent_after_close = closed == 0

-- A close in the callback of the same handle, and the folder is watched again after it.
local calls = 0
local c; c = watch('c', function() calls = calls + 1; if not c:is_closing() then c:close() end end)
vim.wait(300)
write('c/one')
res.closed_in_callback = late and vim.wait(limit, function() return calls > 0 end, 10)
calls = 0
write('c/two')
vim.wait(200)
res.no_call_after = calls == 0
if not c:is_closing() then c:close() end -- only when the system told nothing
local again = false
local d = watch('c', function(_, file) again = again or file == 'three' end)
vim.wait(300)
write('c/three')
res.watched_again = late and vim.wait(limit, function() return again end, 10)

-- stop() and start() of one handle.
d:stop()
res.inactive = d:is_active() == false
again = false
assert(d:start(root .. '/c', {}, function(_, file) again = again or file == 'four' end))
vim.wait(300)
write('c/four')
res.started_again = late and vim.wait(limit, function() return again end, 10)
d:close()

-- Many of them, while another program writes into the folders.
local took = {}
for i = 1, tonumber(vim.env.WATCH_ROUNDS) do
  local handles = {}
  for k, name in ipairs({ 'b', 'c', 'd' }) do handles[k] = watch(name, function() end) end
  vim.wait(i % 5)
  for _, handle in ipairs(handles) do
    local t = uv.hrtime()
    handle:close()
    took[#took + 1] = (uv.hrtime() - t) / 1e6
  end
end
write('a/two')
res.other_still_goes_on = late and vim.wait(limit, function() return kept.two end, 10)
a:close()
vim.wait(20)
res.left = 0
uv.walk(function(handle) if handle:get_type() == 'fs_event' and not handle:is_closing() then res.left = res.left + 1 end end)
table.sort(took)
local file = assert(io.open(out, 'w'))
file:write(vim.json.encode({ res = res, late = late or -1, median = took[#took / 2], worst = took[#took] }))
file:close()
vim.cmd('qa!')
"""


def run(editor: str, home: Path, rounds: str) -> dict:
    root = home / "watched"
    for name in "abcd":
        (root / name).mkdir(parents=True)
    (home / "script.lua").write_text(SCRIPT, encoding="utf-8")
    out = home / "out.json"
    env = editor_env(editor, home, WATCH_ROOT=str(root.resolve()), WATCH_OUT=str(out), WATCH_ROUNDS=rounds)
    done = threading.Event()

    def writer() -> None:
        n = 0
        while not done.wait(0.002):
            (root / "d" / f"w{n % 50}").write_text(str(n), encoding="utf-8")
            n += 1

    thread = threading.Thread(target=writer)
    thread.start()
    try:
        proc = subprocess.run(
            [editor, "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {home / 'script.lua'}"],
            env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=420, check=False,
        )
    finally:
        done.set()
        thread.join()
    assert proc.returncode == 0, f"{editor}: rc {proc.returncode}\n{proc.stderr[-1500:]}"
    assert out.exists(), f"{editor}: no result\n{proc.stderr[-1500:]}"
    return json.loads(out.read_text(encoding="utf-8"))


def main() -> int:
    editor = str(Path(sys.argv[1]).resolve())
    with tempfile.TemporaryDirectory(prefix="rvim-fs-event-") as tmp:
        # With nvim: a second argument of 5, as each of its 450 closes would wait.
        got = run(editor, Path(tmp), sys.argv[2] if len(sys.argv) > 2 else "150")
    want = {
        "closing": True, "other_goes_on": True, "silent_after_close": True, "closed_in_callback": True,
        "no_call_after": True, "watched_again": True, "inactive": True, "started_again": True,
        "other_still_goes_on": True, "left": 0,
    }  # fmt: skip
    told = got["late"] >= 0
    if not told:
        print("the system told no change within 30 s: the events themselves are NOT tested here")
        for name in ("other_goes_on", "closed_in_callback", "watched_again", "started_again", "other_still_goes_on"):
            want.pop(name), got["res"].pop(name, None)
    assert got["res"] == want, f"a change is told after {got['late']:.0f} ms: {got['res']}"
    # nvim 0.12.6 has a median of 20 ms and more here, on a quiet Mac too.
    assert got["median"] < 2, f"a close takes {got['median']:.2f} ms"
    print(f"fs_event_close_parity: ok (a close: median {got['median']:.3f} ms, worst {got['worst']:.2f} ms, a change is told after {got['late']:.0f} ms)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
