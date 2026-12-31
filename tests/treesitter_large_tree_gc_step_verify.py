#!/usr/bin/env python3
"""A fresh parse of a large TSTree pays a Lua GC step sized like the tree (W3-f).

LuaJIT sees a tree as an 8-byte userdata, so with a small Lua heap a dead 60k-line tree
(~67 MiB of nodes) waits several opens for a GC cycle (perf v3 `open_large` peak 316-380 vs
290 MiB).

Live part (needs build/reovim, macOS), without any collectgarbage() call:
- pace: 6 fresh parses of one 60k-line buffer, each dropping the previous tree; the
  previous tree must be collected by the next parse and the footprint must stay below
  base + 2.5 trees (the baseline keeps up to 4 dead trees);
- same-buffer reparse: `:e!` + `invalidate(true)` on a 60k-line file with an attached
  LanguageTree (full reparse each time) keeps the footprint bounded the same way;
- reentrancy: finalizers that run inside the step free small trees, a large tree whose copy is
  still alive, and a large tree alone, and run a Lua __gc that itself parses.
"""
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
TS = ROOT / "crates/lua/src/lua/treesitter.rs"
STACK = ROOT / "crates/lua/src/lua/stack.rs"
NATIVE = ROOT / "crates/lua/src/lua/stack/native.rs"
NVIM_BIN = ROOT / "build/reovim/bin/nvim"
RUNTIME_DIR = ROOT / "runtime"


def verify_source_contracts():
    src = TS.read_text()
    stack_src = STACK.read_text()
    parse = src[src.index("pub extern \"C-unwind\" fn reovim_ts_parser_parse"):]
    parse = parse[:parse.index("\n}\n")]
    # only fresh parses: incremental parses happen on every edit and share nodes
    assert re.search(
        r"let fresh_gc_kib = if old_is_none \{\s*large_tree_gc_step_kib\(owned_tree\.descendant_count\(\)\)\s*\} else \{\s*None\s*\};",
        parse,
    )
    # the step runs after the tree is pushed (rooted on the stack) and the ranges are freed
    push_m = re.search(r"reovim_ts_push_tree\(lua, owned_tree\)", parse)
    gc_m = re.search(r"if let Some\(kib\) = fresh_gc_kib \{\s*lua\.gc_step\(kib\);\s*\}", parse)
    assert push_m and gc_m and gc_m.start() > push_m.start()
    assert gc_m.start() > parse.index("drop(changed)")
    step = src[src.index("pub(super) const fn large_tree_gc_step_kib"):]
    step = step[:step.index("pub extern \"C-unwind\" fn reovim_ts_push_querycursor")]
    assert "LARGE_TREE_MIN_NODES" in step, "only a large tree pays"
    assert "const LARGE_TREE_MIN_NODES: u32 = 100_000;" in src
    assert "GC_STEP_MAX_KIB" in step
    cap = re.search(r"const GC_STEP_MAX_KIB: u32 = ([0-9_* ]+);", src)
    assert cap and eval(cap.group(1).replace("_", "")) <= 64 * 1024, "explicit step cap <= 64 MiB"
    assert re.search(r"/// `LUA_GCSTEP`\n    Step = 5,", NATIVE.read_text())
    assert "lua_gc(self, Collect::Step, kib)" in stack_src


LUA = r"""
local ffi = require('ffi')
ffi.cdef('int proc_pid_rusage(int pid, int flavor, void *buffer); int getpid(void);')
local info = ffi.new('uint64_t[37]')  -- rusage_info_v4; ri_phys_footprint is the 10th u64
local function footprint()
  assert(ffi.C.proc_pid_rusage(ffi.C.getpid(), 4, info) == 0)
  return tonumber(info[9])
end
local MiB = 2 ^ 20
local lines = {}
for i = 0, 59999 do lines[#lines + 1] = ('local value_%d = "한글🙂 %d"'):format(i, i) end
local file = os.getenv('W3F_FILE')
vim.fn.writefile(lines, file)
-- raw parser:parse() on a buffer needs included ranges (as in nvim); use one string
local text = table.concat(lines, '\n')
lines = nil
collectgarbage('collect')
collectgarbage('collect')

assert(vim.treesitter.language.add('lua'))
-- pace: no collectgarbage() from here on
local parser = vim._create_ts_parser('lua')
local base = footprint()
local seen = setmetatable({}, { __mode = 'v' })
local tree = parser:parse(nil, text, true)
seen[1] = tree
local tree_size = footprint() - base
assert(tree_size > 20 * MiB, ('expected a large tree, got %.1f MiB'):format(tree_size / MiB))
local peak = 0
for i = 2, 6 do
  tree = nil
  tree = parser:parse(nil, text, true)
  seen[i] = tree
  assert(seen[i - 1] == nil, ('tree %d still alive after fresh parse %d'):format(i - 1, i))
  peak = math.max(peak, footprint() - base)
end
assert(peak < 2.5 * tree_size, ('pace: peak +%.1f MiB, tree %.1f MiB'):format(peak / MiB, tree_size / MiB))
io.stdout:write(('pace: tree %.1f MiB, peak +%.1f MiB\n'):format(tree_size / MiB, peak / MiB))
tree = nil

-- same-buffer full reparse (:e! reloads -> LanguageTree:invalidate(true) -> old tree nil)
vim.cmd('silent edit ' .. vim.fn.fnameescape(file))
local ltree = vim.treesitter.get_parser(0, 'lua')
ltree:parse()
local reload_peak, times = 0, {}
for iter = 1, 5 do
  -- Track the old TSTree via a weak ref rather than pinning it in a local across
  -- parse(); a strong local prevents step_gc_for_large_tree from collecting it
  -- during parse(), forcing 2-3 trees to coexist in RSS.
  local prev = setmetatable({ t = ltree:trees()[1] }, { __mode = 'v' })
  -- only the first :e! reaches on_reload (same in nvim), so also invalidate(true) like it does
  vim.cmd('silent edit!')
  ltree:invalidate(true)
  local t0 = vim.uv.hrtime()
  ltree:parse()
  times[#times + 1] = (vim.uv.hrtime() - t0) / 1e6
  -- prev.t == nil proves both a full reparse (old tree unreferenced) and GC collection.
  assert(prev.t == nil, ('reload %d: previous tree still alive after fresh parse'):format(iter))
  assert(ltree:trees()[1]:root():named_child_count() == 60000)
  -- Compare against clean pre-pace `base` rather than a post-pace `reload_base` that
  -- macOS libmalloc MADV_FREE_REUSABLE can transiently depress below 1 tree (~41 MiB).
  reload_peak = math.max(reload_peak, footprint() - base)
end
assert(reload_peak < 2.5 * tree_size, ('reload: peak +%.1f MiB'):format(reload_peak / MiB))
io.stdout:write(('reload: peak +%.1f MiB, parse ms %s\n'):format(reload_peak / MiB,
  table.concat(vim.tbl_map(function(t) return ('%.1f'):format(t) end, times), ' ')))

-- reentrancy: finalizers that run inside the step
local small = vim._create_ts_parser('lua')
for i = 1, 200 do small:parse(nil, ('local x%d = %d'):format(i, i), true) end  -- dead
local shared = parser:parse(nil, text, true)
local copy = shared:copy()
shared = nil  -- large tree with a live copy
local dead_large = parser:parse(nil, text, true)
seen.dead = dead_large
dead_large = nil  -- large tree without a copy
local inner = setmetatable({}, { __mode = 'v' })
local ran = false
local proxy = newproxy(true)
getmetatable(proxy).__gc = function()
  local t = vim._create_ts_parser('lua'):parse(nil, 'local inner = 1', true)
  ran = t:root():named_child_count() == 1
end
proxy = nil
tree = parser:parse(nil, text, true)
assert(seen.dead == nil, 'dead large tree not collected by the step')
assert(ran, 'Lua __gc that parses did not run inside the step')
assert(copy:root():named_child(59999):type() == 'variable_declaration', 'copy of a freed handle')
assert(tree:root():named_child(59999):type() == 'variable_declaration', 'new tree after the step')
copy, tree = nil, nil
collectgarbage('collect')
io.stdout:write('ok\n')
vim.cmd('qa!')
"""


def verify_live():
    if sys.platform != "darwin" or not NVIM_BIN.is_file() or not RUNTIME_DIR.is_dir():
        print("skip live: needs macOS and build/reovim")
        return
    with tempfile.TemporaryDirectory() as tmp:
        script = Path(tmp) / "w3f.lua"
        script.write_text(LUA)
        proc = subprocess.run([str(NVIM_BIN), "--headless", "-u", "NONE", "-i", "NONE", "-n", "-l", str(script)],
                              env=editor_env(NVIM_BIN, VIMRUNTIME=str(RUNTIME_DIR), W3F_FILE=str(Path(tmp) / "large.lua")),
                              capture_output=True, text=True, timeout=180)
    sys.stdout.write(proc.stdout)
    if proc.returncode != 0 or "ok" not in proc.stdout:
        sys.stderr.write(f"stderr:\n{proc.stderr}\n")
        raise SystemExit(f"live large-tree GC step check failed (rc={proc.returncode})")


if __name__ == "__main__":
    verify_source_contracts()
    verify_live()
    print("treesitter_large_tree_gc_step_verify: ok")
