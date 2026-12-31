"""FLASH memory-stability and workload suite, Neovim vs Rvi (harness v2).

Changes from v1:
- `work_ms` is measured inside the editor (vim.uv.hrtime) around the workload only;
  harness sleeps, forced GC and RSS snapshots are no longer part of the timing
  (v1 `elapsed_ms` included 1.2-2.1 s of sleeps per experiment);
- the editor must go quiet after startup before the baseline snapshot;
- Exp A memory drift compares settled post-wipe RSS of wave 2 and 3 (v1 compared
  against wave 1, whose snapshot was taken before macOS reclaimed freed pages);
- the old Exp C did not measure the regex engine (its patterns matched on the next
  line, 400 searches took ~1 ms in total); it is kept as Exp C2 (:s + undo churn)
  and regex timing moves to the isolated tests/benchmarks/regex suite;
- Exp B asserts that every edit really created its own undo block;
- per-experiment summary with medians, diff and diff %.
"""
import argparse
import json
from pathlib import Path
import sys
import tempfile
import time

from harness import UI, compare, finish, paired_order, provenance, spawn

MIB = 2 ** 20


def _attach(proc, settle_s):
    ui = UI(proc)
    ui.call("nvim_ui_attach", 120, 40, {"rgb": True, "ext_linegrid": True})
    ui.lua("assert(require('state').config_root == vim.uv.fs_realpath(vim.fn.stdpath('config'))); "
           "assert(vim.v.errmsg == '', vim.v.errmsg)")
    ui.settle(settle_s)
    return ui


def _snapshot(ui, settle_s=0.3):
    """Full GC, let the allocator settle, then read RSS and Lua heap (not timed)."""
    ui.lua("collectgarbage('collect'); collectgarbage('collect')")
    time.sleep(settle_s)
    return ui.lua("return {rss = vim.uv.resident_set_memory(), lua_kb = collectgarbage('count')}")


def _run(binary, config, project, directory, entry, settle_s, body):
    with spawn(binary, config, project, directory, entry) as proc:
        try:
            ui = _attach(proc, settle_s)
            result = body(ui)
            result["peak_rss_bytes"] = finish(proc, ui)
            return result
        finally:
            if proc.returncode is None:
                proc.kill()


def timed(lua_body):
    """Wrap a Lua chunk so the call returns its in-editor wall time in ms."""
    return f"local __t = vim.uv.hrtime()\n{lua_body}\nreturn (vim.uv.hrtime() - __t) / 1e6"


def _waves(ui, call, count, settle_s=0.3):
    baseline = _snapshot(ui)
    work, waves = 0.0, []
    for _ in range(count):
        work += ui.lua(timed(call))
        waves.append(_snapshot(ui, settle_s))
    return {"work_ms": work, "baseline": baseline, "waves": waves,
            "drift_w1_to_wn_bytes": waves[-1]["rss"] - waves[0]["rss"],
            "residual_bytes": waves[-1]["rss"] - baseline["rss"]}


# ---------------------------------------------------------------------------
# Exp A: 150 buffers x 3 waves (open + diagnostics + virt_text extmarks -> wipe)
# ---------------------------------------------------------------------------
EXP_A_LUA = r"""
local api = vim.api
local ns = api.nvim_create_namespace('mem_stab_a')
local dns = api.nvim_create_namespace('mem_stab_a_diag')
ExpA = {}
function ExpA.open_batch(first, last)
  for i = first, last do
    vim.cmd('silent hide edit ' .. string.format('buf_%03d.lua', i))
    local b = api.nvim_get_current_buf()
    local diags = {}
    for k = 0, 14 do
      diags[k + 1] = {lnum = 5 + k * 20, col = 2, end_col = 8,
        severity = vim.diagnostic.severity.WARN, source = 'stab',
        message = 'diagnostic payload ' .. i .. ':' .. k}
      api.nvim_buf_set_extmark(b, ns, 5 + k * 20, 0, {virt_text = {{'  -- note ' .. i .. ':' .. k, 'Comment'}}})
    end
    vim.diagnostic.set(dns, b, diags)
  end
  vim.cmd('redraw')
end
function ExpA.wipe_all_except_anchor()
  vim.cmd('silent hide edit anchor.lua')
  local anchor = api.nvim_get_current_buf()
  for _, b in ipairs(api.nvim_list_bufs()) do
    if b ~= anchor then pcall(api.nvim_buf_delete, b, {force = true}) end
  end
  vim.cmd('redraw')
  assert(#api.nvim_list_bufs() == 1, 'buffers remaining: ' .. #api.nvim_list_bufs())
end
"""


def exp_a(ui):
    ui.lua(EXP_A_LUA)
    baseline = _snapshot(ui)
    work, peaks, after_wipe, after_wipe_settled = 0.0, [], [], []
    for _ in range(3):
        for start in range(1, 151, 25):
            work += ui.lua(timed(f"ExpA.open_batch({start}, {min(start + 24, 150)})"))
        peaks.append(ui.lua("return {rss = vim.uv.resident_set_memory()}"))
        work += ui.lua(timed("ExpA.wipe_all_except_anchor()"))
        after_wipe.append(_snapshot(ui, 0.5))
        after_wipe_settled.append(_snapshot(ui, 2.0))
    final = _snapshot(ui, 1.5)
    return {
        "work_ms": work, "baseline": baseline, "wave_peaks": peaks,
        "wave_after_wipe": after_wipe, "wave_after_wipe_settled": after_wipe_settled,
        "final_idle": final,
        "drift_w2_to_w3_bytes": after_wipe_settled[2]["rss"] - after_wipe_settled[1]["rss"],
        "residual_bytes": final["rss"] - baseline["rss"],
    }


# ---------------------------------------------------------------------------
# Exp B: 600 separate undo blocks on 20k lines, undo all, clear undo (x3)
# ---------------------------------------------------------------------------
EXP_B_LUA = r"""
local api = vim.api
ExpB = {}
function ExpB.edit_rounds(n)
  local line_count = api.nvim_buf_line_count(0)
  for i = 1, n do
    local lnum = ((i * 31) % (line_count - 60)) + 1
    local lines = {}
    for k = 1, 20 do
      lines[k] = string.format('local mutated_%d_%d = "한글테스트_%d_payload_abcdef"', i, k, lnum + k)
    end
    vim.o.undolevels = vim.o.undolevels  -- break the undo sequence: one block per edit
    api.nvim_buf_set_lines(0, lnum, lnum + 20, false, lines)
  end
  vim.cmd('redraw')
end
function ExpB.undo_all(n)
  for _ = 1, n do vim.cmd('silent! undo') end
  vim.cmd('redraw')
end
function ExpB.clear_undo()
  local old = vim.bo.undolevels
  vim.bo.undolevels = -1
  vim.cmd('silent normal! a \x08')
  vim.bo.undolevels = old
  vim.cmd('redraw')
  assert(#vim.fn.undotree().entries == 0, 'undo tree not cleared')
end
"""


def exp_b(ui):
    ui.lua(EXP_B_LUA)
    baseline = _snapshot(ui)
    work, checkpoints = 0.0, []
    for rnd in range(3):
        work += ui.lua(timed("ExpB.edit_rounds(200)"))
        blocks = ui.lua("return #vim.fn.undotree().entries")
        assert blocks == 200, f"expected 200 undo blocks, got {blocks}"
        after_edit = ui.lua("return {rss = vim.uv.resident_set_memory()}")
        work += ui.lua(timed("ExpB.undo_all(200)"))
        after_undo = _snapshot(ui)
        work += ui.lua(timed("ExpB.clear_undo()"))
        after_clear = _snapshot(ui, 0.4)
        checkpoints.append({"round": rnd + 1, "after_edit": after_edit,
                            "after_undo": after_undo, "after_clear": after_clear})
    return {"work_ms": work, "baseline": baseline, "checkpoints": checkpoints,
            "drift_r1_to_r3_bytes": checkpoints[2]["after_clear"]["rss"] - checkpoints[0]["after_clear"]["rss"],
            "residual_bytes": checkpoints[2]["after_clear"]["rss"] - baseline["rss"]}


# ---------------------------------------------------------------------------
# Exp C2: substitute + undo churn on 20k unicode lines (old Exp C workload)
# ---------------------------------------------------------------------------
EXP_C2_LUA = r"""
ExpC2 = {}
function ExpC2.run_wave(iters)
  for _ = 1, iters do
    vim.cmd([[silent! 1,500s/\vvalue_(\d+)/val_\1/g]])
    vim.cmd('silent! undo')
  end
  assert(vim.fn.getline(1):match('^local value_0 '))
  vim.cmd('redraw')
end
"""


def exp_c2(ui):
    ui.lua(EXP_C2_LUA)
    return _waves(ui, "ExpC2.run_wave(10)", 4)


# ---------------------------------------------------------------------------
# Exp D: 4-way split tab, redraw, tabclose! (120 cycles)
# ---------------------------------------------------------------------------
EXP_D_LUA = r"""
ExpD = {}
function ExpD.cycle_tabs(n)
  for _ = 1, n do
    vim.cmd('silent tabnew anchor.lua')
    vim.cmd('silent vsplit medium20k.lua')
    vim.cmd('silent split anchor.lua')
    vim.cmd('silent vsplit medium20k.lua')
    vim.cmd('redraw')
    vim.cmd('silent tabclose!')
  end
  vim.cmd('redraw')
  assert(#vim.api.nvim_list_tabpages() == 1 and #vim.api.nvim_list_wins() == 1)
end
"""


def exp_d(ui):
    ui.lua(EXP_D_LUA)
    return _waves(ui, "ExpD.cycle_tabs(30)", 4)


# ---------------------------------------------------------------------------
# Exp E: 2000 extmarks (hl + sign + virt_text) x 10 cycles x 4 waves
# ---------------------------------------------------------------------------
EXP_E_LUA = r"""
local api = vim.api
local ns = api.nvim_create_namespace('mem_stab_e')
ExpE = {}
function ExpE.cycle_extmarks(cycles, count)
  local lines = api.nvim_buf_line_count(0)
  for c = 1, cycles do
    for i = 0, count - 1 do
      local row = (i * 7) % (lines - 1)
      api.nvim_buf_set_extmark(0, ns, row, 0, {end_row = row, end_col = 10,
        hl_group = 'DiagnosticWarn', sign_text = 'W', sign_hl_group = 'DiagnosticWarn',
        virt_text = {{'  // extmark_' .. c .. '_' .. i, 'Comment'}}})
    end
    vim.cmd('redraw')
    api.nvim_buf_clear_namespace(0, ns, 0, -1)
    vim.cmd('redraw')
  end
  assert(#api.nvim_buf_get_extmarks(0, ns, 0, -1, {}) == 0)
end
"""


def exp_e(ui):
    ui.lua(EXP_E_LUA)
    return _waves(ui, "ExpE.cycle_extmarks(10, 2000)", 4, settle_s=0.4)


EXPERIMENTS = {
    "exp_a_buffer_churn_150x3": ("anchor.lua", exp_a),
    "exp_b_undo_churn_600": ("medium20k.lua", exp_b),
    "exp_c2_substitute_undo_40": ("medium20k.lua", exp_c2),
    "exp_d_tab_split_120": ("anchor.lua", exp_d),
    "exp_e_extmark_80k": ("medium20k.lua", exp_e),
}


def write_fixtures(project: Path):
    (project / "anchor.lua").write_text("".join(f'local anchor_{i} = "한글🙂 {i}"\n' for i in range(1000)))
    (project / "medium20k.lua").write_text(
        "".join(f'local value_{i} = "한글🙂 {i} payload_text"\n' for i in range(20000)))
    for idx in range(1, 151):
        (project / f"buf_{idx:03d}.lua").write_text(
            "".join(f'local b{idx}_v{j} = "한글🙂 {idx}:{j}"\n' for j in range(600)))


def summarize(experiments):
    out = {}
    for name, sides in experiments.items():
        if not sides["nvim"] or not sides["rvi"]:
            continue

        def both(get):
            return compare([get(r) for r in sides["nvim"]], [get(r) for r in sides["rvi"]])

        row = {"work_ms": both(lambda r: r["work_ms"]),
               "peak_maxrss_mib": both(lambda r: r["peak_rss_bytes"] / MIB)}
        if "residual_bytes" in sides["nvim"][0]:
            row["residual_mib"] = both(lambda r: r["residual_bytes"] / MIB)
        out[name] = row
    return out


def print_summary(summary):
    def fmt(c, unit):
        pct = f" ({c['diff_pct']:+.1f}%)" if c["diff_pct"] is not None else ""
        return f"{c['nvim']:.2f} / {c['rvi']:.2f} {unit}{pct}"

    print("experiment                   work nvim / rvi            peak maxrss nvim / rvi      residual nvim / rvi")
    for name, row in summary.items():
        line = f"{name:28} {fmt(row['work_ms'], 'ms'):26} {fmt(row['peak_maxrss_mib'], 'MiB'):27}"
        if "residual_mib" in row:
            line += f" {row['residual_mib']['nvim']:.2f} / {row['residual_mib']['rvi']:.2f} MiB"
        print(line)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--nvim", type=Path, required=True)
    parser.add_argument("--rvi", type=Path, required=True)
    parser.add_argument("--config", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--pairs", type=int, default=3)
    parser.add_argument("--settle", type=float, default=3.0, help="minimum startup settle seconds")
    parser.add_argument("--only", action="append", choices=sorted(EXPERIMENTS),
                        help="run only these experiments (repeatable)")
    args = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("peak RSS reporting assumes macOS wait4 units")

    selected = {k: v for k, v in EXPERIMENTS.items() if not args.only or k in args.only}
    report = {"harness": "v2", "pairs": args.pairs, "settle_s": args.settle,
              "provenance": provenance(args.nvim, args.rvi, args.config),
              "experiments": {k: {"nvim": [], "rvi": []} for k in selected}}
    with tempfile.TemporaryDirectory(prefix="flash-mem-stab-") as tmp:
        project = Path(tmp) / "project"
        project.mkdir()
        write_fixtures(project)
        for exp_name, (entry, body) in selected.items():
            for pair in range(args.pairs):
                for editor in paired_order(pair):
                    run_dir = Path(tmp) / f"{exp_name}-p{pair}-{editor}"
                    run_dir.mkdir()
                    binary = args.nvim if editor == "nvim" else args.rvi
                    data = _run(binary, args.config.resolve(), project, run_dir, entry, args.settle, body)
                    report["experiments"][exp_name][editor].append(data)
                    args.output.write_text(json.dumps(report, indent=1) + "\n")
                    print(f"{exp_name} pair={pair + 1} {editor}: work={data['work_ms']:.1f}ms "
                          f"peak={data['peak_rss_bytes'] / MIB:.2f}MiB", flush=True)
    report["summary"] = summarize(report["experiments"])
    args.output.write_text(json.dumps(report, indent=1) + "\n")
    print_summary(report["summary"])


if __name__ == "__main__":
    main()
