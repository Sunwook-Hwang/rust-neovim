#!/usr/bin/env python3
"""A dead large TSTree costs the main thread nothing, and its memory comes back.

The nodes of a 60k-line Lua tree take 20 to 65 ms to free. The ts-tree-reaper thread does that, so
that the garbage collector of Lua holds no key.

Live part (needs build/reovim, macOS): parse a 60k-line buffer, wipe it and collect. The collection
takes the main thread as long as one without a dead tree, and soon after it the phys footprint is
down by most of the tree. Also checks that dropping one handle of a shared large tree keeps the
other handle valid.
"""
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
NVIM_BIN = ROOT / "build/reovim/bin/nvim"
RUNTIME_DIR = ROOT / "runtime"


LUA = r"""
local ffi = require('ffi')
ffi.cdef('int proc_pid_rusage(int pid, int flavor, void *buffer); int getpid(void); uint64_t clock_gettime_nsec_np(int clock);')
local info = ffi.new('uint64_t[37]')  -- rusage_info_v4; ri_phys_footprint is the 10th u64
local function footprint()
  assert(ffi.C.proc_pid_rusage(ffi.C.getpid(), 4, info) == 0)
  return tonumber(info[9])
end
local function collect()  -- ms of CPU that a collection takes in this thread
  local started = ffi.C.clock_gettime_nsec_np(16)  -- CLOCK_THREAD_CPUTIME_ID
  collectgarbage('collect')
  collectgarbage('collect')
  return tonumber(ffi.C.clock_gettime_nsec_np(16) - started) / 1e6
end
local lines = {}
for i = 0, 59999 do lines[#lines + 1] = ('local value_%d = "한글🙂 %d"'):format(i, i) end
local before = footprint()
local buf = vim.api.nvim_create_buf(true, false)
vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
local tree = vim.treesitter.get_parser(buf, 'lua'):parse()[1]
assert(tree:root():named_child_count() == 60000)
-- shared copy: dropping one handle of a large tree must leave the other usable
local copy = tree:copy()
tree = nil
collectgarbage('collect')
collectgarbage('collect')
assert(copy:root():named_child(59999):type() == 'variable_declaration')
local parsed = footprint()
copy = nil
vim.api.nvim_buf_delete(buf, { force = true })
lines = nil
local with_tree = collect()
local without = collect()
local tree_size = parsed - before
vim.wait(10000, function() return parsed - footprint() > tree_size / 2 end, 5)
local after = footprint()
assert(tree_size > 20 * 2 ^ 20, ('expected a large tree, got %.1f MiB'):format(tree_size / 2 ^ 20))
assert(parsed - after > tree_size / 2, ('footprint %.1f -> %.1f MiB after collect (tree %.1f MiB)'):format(
  parsed / 2 ^ 20, after / 2 ^ 20, tree_size / 2 ^ 20))
-- the nodes take 20 ms and more, the rest of the garbage 2 ms
assert(with_tree - without < 8, ('the collection took %.1f ms with the dead tree, %.1f ms without'):format(with_tree, without))
io.stdout:write(('collect %.1f ms with the dead tree, %.1f ms without\n'):format(with_tree, without))
io.stdout:write('ok\n')
vim.cmd('qa!')
"""


def verify_live():
    if sys.platform != "darwin" or not NVIM_BIN.is_file() or not RUNTIME_DIR.is_dir():
        print("skip live: needs macOS and build/reovim")
        return
    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as handle:
        handle.write(LUA)
        script = Path(handle.name)
    try:
        proc = subprocess.run([str(NVIM_BIN), "--headless", "-u", "NONE", "-i", "NONE", "-n", "-l", str(script)],
                              env=editor_env(NVIM_BIN, VIMRUNTIME=str(RUNTIME_DIR)),
                              capture_output=True, text=True, timeout=120)
    finally:
        script.unlink(missing_ok=True)
    sys.stdout.write(proc.stdout)
    if proc.returncode != 0 or "ok" not in proc.stdout:
        sys.stderr.write(f"stdout:\n{proc.stdout}\nstderr:\n{proc.stderr}\n")
        raise SystemExit(f"live large-tree delete check failed (rc={proc.returncode})")


if __name__ == "__main__":
    verify_live()
    print("treesitter_large_tree_delete_verify: ok")
