#!/usr/bin/env python3
"""Event-callback benchmark driven by real input (`nvim_input`), FLASH-lua vs FLASH-steel.

`--event` picks the path (default `cursormoved`):
  - `cursormoved`: `j`/`k` moves, driven from CursorMoved
  - `textchanged`: `rx`/`ry` normal-mode edits, driven from TextChanged
  - `insert`: typing `x` in Insert mode, driven from TextChangedI (InsertCharPre, CursorMovedI
    and TextChangedI callbacks all run per key)

Scripted `normal!`, `:undo` and `nvim_feedkeys(..., "x")` never reach the main loop's
`normal_check()`/insert-mode wait, so CursorMoved, TextChanged, InsertCharPre and TextChangedI
do not fire there. The notes below describe the original CursorMoved case.

`vim.cmd("normal! j")` inside a script never reaches `normal_check()`, so it does not fire
CursorMoved: a loop of `normal!` moves measures ex-command overhead, not the autocmd path.
This probe instead feeds `j`/`k` with `nvim_input()` from a CursorMoved driver autocmd, so
each move goes through the main loop and dispatches every registered CursorMoved callback.
The next key is only sent from inside CursorMoved, so a run can only finish if the event
really fired once per move (a watchdog fails the run if it stalls).

Each run measures two phases in the same process:
  - `all`:  the config's CursorMoved callbacks + the driver
  - `none`: after `nvim_clear_autocmds({event = 'CursorMoved'})`, driver only
`callbacks_us = all - none` is the cost of the config's CursorMoved callbacks per move.

Usage:
  python3 docs/benchmarks/cursor-moved-input-bench.py \
      --bin build/stable/bin/nvim --dotfiles ~/01_code/dotfiles --pairs 16 \
      --json /tmp/cursor-moved.json
"""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
from typing import Any

PROBE_LUA = r"""
local out = os.getenv('BENCH_OUT')
local moves = tonumber(os.getenv('BENCH_MOVES'))
local warmup = tonumber(os.getenv('BENCH_WARMUP'))
local synth_us = tonumber(os.getenv('BENCH_SYNTH_CB_US') or '0')
local event = os.getenv('BENCH_EVENT')
local keys = vim.split(os.getenv('BENCH_KEYS'), ',')
local setup = os.getenv('BENCH_SETUP')
local cleared = vim.split(os.getenv('BENCH_CLEAR'), ',')
local hr = vim.uv.hrtime
local function cpu_us()
  local r = vim.uv.getrusage()
  return (r.utime.sec + r.stime.sec) * 1e6 + r.utime.usec + r.stime.usec
end
local finished = false
local function finish(result)
  if finished then return end
  finished = true
  local f = assert(io.open(out, 'w'))
  f:write(vim.json.encode(result))
  f:close()
  vim.cmd('qa!')
end

if synth_us > 0 then
  -- Test hook: a callback with a known cost, so the probe can be checked end to end.
  vim.api.nvim_create_autocmd(event, { callback = function()
    local stop = hr() + synth_us * 1000
    while hr() < stop do end
  end })
end

local res, progress, stage = {}, 0, 'all'
local watchdog = vim.uv.new_timer()
local last = -1
local wd_ms = tonumber(os.getenv('BENCH_WATCHDOG_MS') or '5000')
watchdog:start(wd_ms, wd_ms, vim.schedule_wrap(function()
  if progress == last then
    watchdog:stop()
    finish({ error = event .. ' chain stalled', progress = progress,
             state = vim.inspect({ mode = vim.api.nvim_get_mode(), tick = vim.b.changedtick,
                                   line = vim.api.nvim_get_current_line(), cursor = vim.api.nvim_win_get_cursor(0),
                                   errmsg = vim.v.errmsg, ft = vim.bo.filetype, stage = stage,
                                   pending = #vim.api.nvim_get_autocmds({ event = event }) }) })
  end
  last = progress
end))

local function phase(label, done)
  local fired, t0, c0 = 0, 0, 0
  local t_start = hr()
  local id
  id = vim.api.nvim_create_autocmd(event, { callback = function()
    fired = fired + 1
    if fired == 1 then res[label .. '_first_ms'] = (hr() - t_start) / 1e6 end
    progress = progress + 1
    if fired == warmup then t0, c0 = hr(), cpu_us() end
    if fired == warmup + moves then
      res[label] = { wall_us = (hr() - t0) / 1000 / moves, cpu_us = (cpu_us() - c0) / moves,
                     fired = fired - warmup }
      vim.api.nvim_del_autocmd(id)
      stage = label .. '-finished'
      -- Not vim.schedule(done): under rvi a scheduled callback can wait seconds on an idle loop
      -- (see the notes), which tripped the watchdog. Calling done inline needs no loop wake-up.
      done()
      return
    end
    vim.api.nvim_input(keys[fired % #keys + 1])
  end })
  local mode = vim.api.nvim_get_mode().mode
  vim.api.nvim_input((mode == 'n' and setup or '') .. keys[1])
end

vim.api.nvim_win_set_cursor(0, { 10, 0 })
vim.schedule(function()
  local callbacks = #vim.api.nvim_get_autocmds({ event = cleared })
  phase('all', function()
    stage = 'clearing'
    vim.api.nvim_clear_autocmds({ event = cleared })
    stage = 'cleared'
    phase('none', function()
      watchdog:stop()
      finish({ all = res.all, none = res.none, first_ms = { res.all_first_ms, res.none_first_ms }, callbacks = callbacks, errmsg = vim.v.errmsg })
    end)
  end)
end)
"""


EVENTS = {
    "cursormoved": {"event": "CursorMoved", "keys": "j,k", "setup": "", "clear": "CursorMoved"},
    "textchanged": {"event": "TextChanged", "keys": "rx,ry", "setup": "", "clear": "TextChanged"},
    "insert": {"event": "TextChangedI", "keys": "x", "setup": "A",
               "clear": "TextChangedI,InsertCharPre,CursorMovedI"},
}


def make_env(dotfiles: Path, variant: str, tmp: Path, vimruntime: Path | None) -> dict[str, str]:
    env = os.environ.copy()
    for key in ("NVIM", "NVIM_LISTEN_ADDRESS", "TMUX"):
        env.pop(key, None)
    xdg = {name: tmp / f"{name}_{variant}" for name in ("cfg", "data", "state", "cache")}
    for d in xdg.values():
        d.mkdir(parents=True, exist_ok=True)
    if variant != "clean":
        appname = "nvim" if variant == "lua" else "rvim"
        (xdg["cfg"] / appname).symlink_to(dotfiles / appname / ".config" / appname)
        env["NVIM_APPNAME"] = appname
    env.update({
        "XDG_CONFIG_HOME": str(xdg["cfg"]),
        "XDG_DATA_HOME": str(xdg["data"]),
        "XDG_STATE_HOME": str(xdg["state"]),
        "XDG_CACHE_HOME": str(xdg["cache"]),
        "TERM": "xterm-256color",
        "FLASH_NO_GIT": "1",
        "FLASH_NO_CTAGS": "1",
        "FLASH_NO_LSP": "1",
    })
    if vimruntime:
        env["VIMRUNTIME"] = str(vimruntime)
    return env


def run_once(args: argparse.Namespace, variant: str, target: Path, probe: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix=f"cm_input_{variant}_", ignore_cleanup_errors=True) as td:
        tmp = Path(td)
        out = tmp / "out.json"
        env = make_env(args.dotfiles, variant, tmp, args.vimruntime)
        env.update({
            "BENCH_OUT": str(out),
            "BENCH_MOVES": str(args.moves),
            "BENCH_WARMUP": str(args.warmup),
            "BENCH_SYNTH_CB_US": str(args.synthetic_callback_us),
            "BENCH_EVENT": EVENTS[args.event]["event"],
            "BENCH_KEYS": EVENTS[args.event]["keys"],
            "BENCH_SETUP": EVENTS[args.event]["setup"],
            "BENCH_CLEAR": EVENTS[args.event]["clear"],
            "BENCH_WATCHDOG_MS": str(args.watchdog_ms),
        })
        argv = [str(args.bin), "--headless"]
        if variant == "clean":
            argv += ["--clean", "-u", "NONE", "-i", "NONE"]
        argv += [str(target), "-S", str(probe)]
        proc = subprocess.run(argv, env=env, cwd=tmp, capture_output=True, text=True, timeout=args.timeout)
        if not out.exists():
            raise RuntimeError(f"{variant}: no result (rc={proc.returncode}): {proc.stderr[-400:]}")
        data = json.loads(out.read_text())
        if "error" in data:
            raise RuntimeError(f"{variant}: {data['error']} after {data.get('progress')} moves {data.get('state')}")
        for phase in ("all", "none"):
            if data[phase]["fired"] != args.moves:
                raise RuntimeError(f"{variant}: {args.event} fired {data[phase]['fired']} != {args.moves}")
        data["callbacks_us"] = data["all"]["wall_us"] - data["none"]["wall_us"]
        data["callbacks_cpu_us"] = data["all"]["cpu_us"] - data["none"]["cpu_us"]
        return data


def summarize(runs: dict[str, list[dict]], variants: list[str]) -> dict:
    metrics = {
        "wall_us": lambda r: r["all"]["wall_us"],
        "cpu_us": lambda r: r["all"]["cpu_us"],
        "callbacks_us": lambda r: r["callbacks_us"],
        "callbacks_cpu_us": lambda r: r["callbacks_cpu_us"],
    }
    summary: dict[str, Any] = {
        v: {name: statistics.median(f(r) for r in runs[v]) for name, f in metrics.items()}
        | {"callbacks": runs[v][0]["callbacks"], "errmsg": sorted({r["errmsg"] for r in runs[v]} - {""})}
        for v in variants
    }
    if variants == ["lua", "steel"]:
        for name in ("wall_us", "cpu_us"):
            pairs = [(metrics[name](l), metrics[name](s)) for l, s in zip(runs["lua"], runs["steel"])]
            summary[f"steel_over_lua_{name}"] = statistics.median(s / l for l, s in pairs)
            summary[f"steel_slower_{name}"] = f"{sum(s > l for l, s in pairs)}/{len(pairs)}"
    return summary


def main() -> int:
    ap = argparse.ArgumentParser(description="Event-callback benchmark driven by real input (nvim_input).")
    ap.add_argument("--event", choices=sorted(EVENTS), default="cursormoved")
    ap.add_argument("--lines", type=int, default=2000, help="lines in the generated target file")
    ap.add_argument("--ext", default="lua", help="target file extension (filetype)")
    ap.add_argument("--bin", type=Path, required=True)
    ap.add_argument("--dotfiles", type=Path, default=Path.home() / "01_code/dotfiles")
    ap.add_argument("--vimruntime", type=Path, help="defaults to the binary's own runtime")
    ap.add_argument("--variants", default="lua,steel", help="comma list of lua, steel, clean")
    ap.add_argument("--pairs", type=int, default=16)
    ap.add_argument("--moves", type=int, default=1000)
    ap.add_argument("--warmup", type=int, default=50)
    ap.add_argument("--synthetic-callback-us", type=int, default=0, help=argparse.SUPPRESS)
    ap.add_argument("--watchdog-ms", type=int, default=5000, help="fail a run if no event fires for this long")
    ap.add_argument("--timeout", type=float, default=180.0)
    ap.add_argument("--json", type=Path)
    args = ap.parse_args()
    variants = args.variants.split(",")

    with tempfile.TemporaryDirectory(prefix="cm_input_work_") as wd:
        work = Path(wd)
        target = work / f"normal.{args.ext}"
        target.write_text("".join(
            f"local item_{i} = {{ id = {i}, name = 'alpha_beta_gamma_{i}', active = true }}\n"
            for i in range(1, args.lines + 1)))
        probe = work / "probe.lua"
        probe.write_text(PROBE_LUA)
        runs: dict[str, list[dict]] = {v: [] for v in variants}
        for i in range(args.pairs):
            for v in (variants if i % 2 == 0 else list(reversed(variants))):
                runs[v].append(run_once(args, v, target, probe))

    result = {"event": args.event, "moves": args.moves, "pairs": args.pairs, "loadavg": os.getloadavg(),
              "summary": summarize(runs, variants), "runs": runs}
    if args.json:
        args.json.write_text(json.dumps(result, indent=2) + "\n")
    for v in variants:
        s = result["summary"][v]
        print(f"{v:6s} per move {s['wall_us']:8.2f}us wall {s['cpu_us']:8.2f}us cpu | "
              f"{s['callbacks']} {args.event} callbacks cost {s['callbacks_us']:7.2f}us wall "
              f"{s['callbacks_cpu_us']:7.2f}us cpu" + (f" | errmsg {s['errmsg']}" if s["errmsg"] else ""))
    for name in ("wall_us", "cpu_us"):
        key = f"steel_over_lua_{name}"
        if key in result["summary"]:
            print(f"steel/lua {name}: {result['summary'][key]:.3f}x "
                  f"(steel slower {result['summary'][f'steel_slower_{name}']})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
