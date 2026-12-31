#!/usr/bin/env python3
"""RS-015: `set_option` copies old/new values only when OptionSet or a UI `option_set` can read them.

1. Counter: with RVI_SET_OPTION_COPY_STATS set, rvi reports how many option values
   `set_option` copied. Startup defaults (direct sets) and `--cmd` sets made while
   starting must not copy (OptionSet does not fire then); runtime sets still do.
2. OptionSet parity with nvim: v:option_old/new/oldlocal/oldglobal/type/command for
   :set, :setlocal, :setglobal, global-local and buffer/window options, `let &l:`,
   nvim_set_option_value, and no OptionSet while starting.
3. UI parity with nvim: `option_set` events for UI options set by `--cmd` and at runtime.

Usage: set_option_saved_copies_parity.py [RVI_BINARY]
"""
import json
import os
import select
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parent.parent
RUNTIME_SETS = 40

CMD_LUA = r"""
vim.g.rs015_events = {}
vim.api.nvim_create_autocmd('OptionSet', { callback = function(ev)
  local e = vim.g.rs015_events
  e[#e + 1] = { name = ev.match, old = vim.v.option_old, new = vim.v.option_new,
    oldlocal = vim.v.option_oldlocal, oldglobal = vim.v.option_oldglobal,
    type = vim.v.option_type, command = vim.v.option_command }
  vim.g.rs015_events = e
end })
vim.o.shiftwidth = 3
vim.o.statusline = '%f %m'
vim.o.tags = './tags,tags,starting'
"""

RUN_LUA = r"""
-- -c commands run while Vim is still starting; OptionSet fires only after that.
vim.defer_fn(function()
local out = os.getenv('RS015_OUT')
vim.cmd('set sw=4')
vim.cmd('setlocal sw=2')
vim.cmd('setglobal sw=8')
vim.cmd('set tags=a,b')
vim.cmd('setlocal tags=c')
vim.cmd('setglobal tags=d')
vim.cmd('set tags<')
vim.cmd('set list')
vim.cmd('set nolist')
vim.cmd('set ft=rs015none')
vim.cmd('let &l:tw = 50')
vim.cmd('let &g:tw = 60')
vim.api.nvim_set_option_value('wrap', false, { scope = 'local' })
vim.o.statusline = '%f'
vim.wo.number = true
vim.bo.shiftwidth = 6
vim.cmd('set sw+=2')
vim.cmd('set cpo-=a')
vim.cmd('set isk+=-')
local events = vim.g.rs015_events
local done = #events
local counted = 19
for i = 1, RUNTIME_SETS - counted do vim.o.statusline = 'x' .. i end
local f = assert(io.open(out, 'w'))
f:write(vim.json.encode({ events = vim.list_slice(events, 1, done) }))
f:close()
vim.cmd('qa!')
end, 0)
""".replace("RUNTIME_SETS", str(RUNTIME_SETS))


def run_probe(binary, label, tmp, stats=None, vimruntime=None):
    cmd_file = Path(tmp) / f"cmd_{label}.lua"
    run_file = Path(tmp) / f"run_{label}.lua"
    out = Path(tmp) / f"out_{label}.json"
    cmd_file.write_text(CMD_LUA)
    run_file.write_text(RUN_LUA)
    env = editor_env(binary, RS015_OUT=str(out))
    if vimruntime:
        env["VIMRUNTIME"] = vimruntime
    env.pop("RVI_SET_OPTION_COPY_STATS", None)
    if stats:
        env["RVI_SET_OPTION_COPY_STATS"] = str(stats)
    proc = subprocess.run(
        [binary, "--clean", "--headless", "-i", "NONE", "-n",
         "--cmd", f"luafile {cmd_file}", "-c", f"luafile {run_file}"],
        env=env, capture_output=True, text=True, timeout=60)
    if not out.exists():
        raise SystemExit(f"FAIL: {label} wrote no result (exit {proc.returncode})\n{proc.stdout}{proc.stderr}")
    return json.loads(out.read_text())


def pack(obj):
    import msgpack
    return msgpack.packb(obj)


def ui_option_events(binary, vimruntime=None):
    """option_set events (name, value) for UI options, from attach and two runtime sets."""
    import msgpack
    names = {"showtabline", "pumblend", "ambiwidth", "termguicolors", "linespace"}
    env = editor_env(binary)
    if vimruntime:
        env["VIMRUNTIME"] = vimruntime
    proc = subprocess.Popen(
        [binary, "--clean", "--embed", "-i", "NONE", "-n",
         "--cmd", "set showtabline=2 pumblend=10", "--cmd", "set ambiwidth=double"],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=env)
    unpacker = msgpack.Unpacker(raw=False)
    events = []
    seq = [0]

    def pump_until(pred, timeout=20):
        end = time.time() + timeout
        while True:
            for msg in unpacker:
                if msg[0] == 2 and msg[1] == "redraw":
                    for name, *updates in msg[2]:
                        if name == "option_set":
                            events.extend((u[0], u[1]) for u in updates if u[0] in names)
                if pred(msg):
                    return msg
            ready = select.select([proc.stdout], [], [], max(0.0, end - time.time()))[0]
            if not ready:
                raise SystemExit(f"FAIL: {binary} --embed timed out")
            unpacker.feed(os.read(proc.stdout.fileno(), 1 << 16))

    def call(method, *args):
        seq[0] += 1
        s = seq[0]
        proc.stdin.write(pack([0, s, method, list(args)]))
        proc.stdin.flush()
        msg = pump_until(lambda m: m[0] == 1 and m[1] == s)
        if msg[2]:
            raise SystemExit(f"FAIL: {method}: {msg[2]}")
        return msg[3]

    try:
        call("nvim_ui_attach", 80, 24, {"rgb": True, "ext_linegrid": True})
        call("nvim_command", "redraw")
        call("nvim_command", "set showtabline=1")
        call("nvim_command", "set pumblend=20 linespace=1")
        call("nvim_command", "redraw")
        call("nvim_eval", "1")
    finally:
        proc.kill()
        proc.wait()
    return events


def main():
    rvi = sys.argv[1] if len(sys.argv) > 1 else "target/release/rvi"
    nvim = oracle_path()
    if not nvim:
        print("FAIL: official nvim not found in PATH", file=sys.stderr)
        return 1
    runtime = str(ROOT / "runtime")
    with tempfile.TemporaryDirectory(prefix="rs015-") as tmp:
        stats = Path(tmp) / "stats.json"
        got = run_probe(rvi, "rvi", tmp, stats=stats, vimruntime=runtime)
        ref = run_probe(nvim, "nvim", tmp)
        if not stats.exists():
            print("FAIL: RVI_SET_OPTION_COPY_STATS was not written", file=sys.stderr)
            return 1
        copies = json.loads(stats.read_text())["saved_copies"]
    if got["events"] != ref["events"]:
        print("FAIL: OptionSet values differ from nvim", file=sys.stderr)
        for a, b in zip(got["events"], ref["events"]):
            if a != b:
                print(f"  rvi:  {json.dumps(a)}\n  nvim: {json.dumps(b)}", file=sys.stderr)
                break
        print(f"  counts rvi={len(got['events'])} nvim={len(ref['events'])}", file=sys.stderr)
        return 1
    ui_rvi = ui_option_events(rvi, runtime)
    ui_ref = ui_option_events(nvim)
    if ui_rvi != ui_ref:
        print(f"FAIL: UI option_set events differ\n  rvi:  {ui_rvi}\n  nvim: {ui_ref}", file=sys.stderr)
        return 1
    # Runtime sets copy 4 values each; startup defaults and --cmd sets copy nothing.
    limit = 4 * RUNTIME_SETS + 64
    if copies > limit:
        print(f"FAIL: set_option copied {copies} saved values (want <= {limit}: "
              f"{RUNTIME_SETS} runtime sets x 4 + slack; startup and --cmd sets copy none)", file=sys.stderr)
        return 1
    print(f"PASS set_option_saved_copies_parity: saved_copies={copies} (limit {limit}), "
          f"OptionSet events={len(got['events'])}, UI option_set events={len(ui_rvi)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
