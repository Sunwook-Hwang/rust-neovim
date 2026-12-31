"""FLASH perf v3: memory (phys footprint), latency and instruction cost, nvim vs rvi.

Every scenario runs in a fresh --embed editor with an isolated HOME/XDG tree.
Order alternates nvim/rvi and rvi/nvim scenario by scenario. Samples start only
after the editor went quiet; counters are read from the harness side with
proc_pid_rusage.
"""
import argparse
from collections import defaultdict
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "flash-release"))

from harness import finish, paired_order, provenance, spawn, tail_regression  # noqa: E402
import rusage  # noqa: E402
from scenarios import DEFAULT_SCENARIOS, ROUNDS, SCENARIO_ROUNDS, SCENARIOS, UI3, write_project  # noqa: E402
from stats import compare_diff, compare_metric, slope  # noqa: E402

MIB = 2 ** 20


class Recorder:
    def __init__(self):
        self.keys, self.bulks = defaultdict(list), defaultdict(list)

    def key(self, op, ms):
        self.keys[op].append(ms)

    def bulk(self, op, ms):
        self.bulks[op].append(ms)


def trial(binary, config, project, directory, scenario, out):
    """Run one scenario in a fresh editor, filling `out` (timeline kept even on failure)."""
    setup, round_fn = SCENARIOS[scenario]
    t0 = time.perf_counter_ns()
    with spawn(binary, config, project, directory, "normal.lua") as proc:
        sampler = rusage.Sampler(proc.pid, t0)
        sampler.start()
        try:
            ui = UI3(proc)
            ui.t0_ns = t0
            ui.call("nvim_ui_attach", 120, 40, {"rgb": True, "ext_linegrid": True})
            ui.lua("assert(require('state').config_root == vim.uv.fs_realpath(vim.fn.stdpath('config'))); "
                   "assert(vim.v.errmsg == '', vim.v.errmsg)")
            ui.settle(3.0)
            at_settle = rusage.read(proc.pid)
            out["startup"] = {"first_flush_ms": (ui.first_flush_ns - t0) / 1e6,
                               "settled_ms": (ui.last_redraw_ns - t0) / 1e6,
                               "footprint": at_settle["footprint"], "instructions": at_settle["instructions"],
                               "cpu_ms": (at_settle["user_ns"] + at_settle["system_ns"]) / 1e6}
            state = setup(ui)
            ui.settle(1.0, quiet_ms=300)
            settle_fp = rusage.read(proc.pid)["footprint"]
            body_start = sampler.now_ms()
            rounds = SCENARIO_ROUNDS.get(scenario, ROUNDS)
            settle_s = 0.2 if rounds > ROUNDS else 0.3
            quiet_ms = 100 if rounds > ROUNDS else 200
            round_fn(ui, Recorder(), state)  # warmup: first-use allocations count for the peak only
            ui.settle(settle_s, quiet_ms=quiet_ms)
            rec, cost, round_fp = Recorder(), defaultdict(list), []
            for _ in range(rounds):
                before, wall = rusage.read(proc.pid), time.perf_counter()
                round_fn(ui, rec, state)
                wall, d = (time.perf_counter() - wall) * 1e3, rusage.delta(before, rusage.read(proc.pid))
                cost["instructions"].append(d["instructions"])
                cost["cycles"].append(d["cycles"])
                cost["cpu_ms"].append((d["user_ns"] + d["system_ns"]) / 1e6)
                cost["wall_ms"].append(wall)
                ui.settle(settle_s, quiet_ms=quiet_ms)
                round_fp.append(rusage.read(proc.pid)["footprint"])
            body_end = sampler.now_ms()
            ui.settle(2.0, quiet_ms=500)
            final = rusage.read(proc.pid)
            out["rounds"] = rounds
            out["memory"] = {"settle": settle_fp, "peak": max(sampler.peak(body_start, body_end) or 0, *round_fp),
                             "after": final["footprint"], "lifetime_max": final["lifetime_max_footprint"],
                             "rounds": round_fp, "drift_per_round": slope(round_fp)}
            out.update(cost=dict(cost), keys=dict(rec.keys), bulk=dict(rec.bulks),
                       marks_ms=[body_start, body_end])
            finish(proc, ui)
        finally:
            sampler.stop()
            out["timeline_ms_kib"] = [[round(t, 1), fp // 1024] for t, fp in sampler.points]
            if proc.returncode is None:
                proc.kill()


# ---------------------------------------------------------------------------
# Summary: one row per metric with pooled stats, CI of the ratio and a verdict
# ---------------------------------------------------------------------------
def _paired(runs, scenario, get):
    """Per-pair sample lists for both editors; pairs where either side failed are dropped."""
    by = defaultdict(dict)
    for r in runs:
        if scenario in (None, r["scenario"]):
            by[r["pair"]].setdefault(r["editor"], []).append(r)
    sides = {"nvim": [], "rvi": []}
    for pair in sorted(by):
        groups = by[pair]
        values = {e: [v for r in groups.get(e, []) if "error" not in r for v in get(r)] for e in sides}
        if all(values.values()):
            for e in sides:
                sides[e].append(values[e])
    return sides["nvim"], sides["rvi"]


def summarize(runs, scenarios):
    rows = []

    def add(area, scenario, metric, unit, get, kinds, floor=None):
        n, r = _paired(runs, scenario, get)
        if not n:
            rows.append({"area": area, "scenario": scenario or "all", "metric": metric, "error": "no paired data"})
            return
        for kind in kinds:
            row = compare_metric(n, r, kind, floor)
            row.update(area=area, scenario=scenario or "all", metric=f"{metric} {kind}" if len(kinds) > 1 else metric,
                       unit=unit, pairs=len(n))
            if kind == "p99":
                rule = tail_regression(row["per_run"]["nvim"], row["per_run"]["rvi"])
                row["tail_flag"] = rule["regression"]
            rows.append(row)

    add("Latency", None, "startup first flush", "ms", lambda r: [r["startup"]["first_flush_ms"]], ["p50"], "bulk")
    add("Latency", None, "startup settled", "ms", lambda r: [r["startup"]["settled_ms"]], ["p50"], "bulk")
    add("Memory", None, "startup footprint", "MiB", lambda r: [r["startup"]["footprint"]], ["p50"], "memory")
    add("CPU cost", None, "startup instructions", "Minstr", lambda r: [r["startup"]["instructions"]], ["p50"],
        "instructions")
    for s in scenarios:
        ops = sorted({op for r in runs if r["scenario"] == s and "keys" in r for op in r["keys"]})
        for op in ops:
            add("Latency", s, op, "ms", lambda r, op=op: r["keys"][op], ["p50", "p95", "p99"])
        bulks = sorted({op for r in runs if r["scenario"] == s and "bulk" in r for op in r["bulk"]})
        for op in bulks:
            add("Latency", s, op + " (in-editor)", "ms", lambda r, op=op: r["bulk"][op], ["p50"], "bulk")
        for key in ("settle", "peak", "after"):
            add("Memory", s, f"footprint {key}", "MiB", lambda r, key=key: [r["memory"][key]], ["p50"], "memory")
        add("CPU cost", s, "instructions / round", "Minstr", lambda r: r["cost"]["instructions"], ["p50"],
            "instructions")
        add("CPU cost", s, "cpu time / round", "ms", lambda r: r["cost"]["cpu_ms"], ["p50"], "bulk")
        add("CPU cost", s, "wall time / round", "ms", lambda r: r["cost"]["wall_ms"], ["p50"], "bulk")
    drift = {}
    for s in scenarios:
        n, r = _paired(runs, s, lambda r: [r["memory"]["drift_per_round"]])
        if n:
            rounds = SCENARIO_ROUNDS.get(s, ROUNDS)
            cmp = compare_diff(n, r)
            drift[s] = {**cmp, "rounds": rounds,
                        "leak_flag": {e: cmp[e] * rounds > 0.5 * MIB for e in ("nvim", "rvi")}}
    return {"rows": rows, "drift_bytes_per_round": drift}


# ---------------------------------------------------------------------------
# Output
# ---------------------------------------------------------------------------
def _fmt(value, unit):
    if unit == "MiB":
        return f"{value / MIB:.2f}"
    if unit == "Minstr":
        return f"{value / 1e6:.1f}"
    return f"{value:.3f}" if value < 10 else f"{value:.1f}"


def _row_md(row):
    if "error" in row:
        return f"| {row['scenario']} | {row['metric']} | - | - | - | - | {row['error']} |"
    lo, hi = row["ratio_ci"]
    flag = " (tail >20% & >1 ms)" if row.get("tail_flag") else ""
    return (f"| {row['scenario']} | {row['metric']} ({row['unit']}) | {_fmt(row['nvim'], row['unit'])} | "
            f"{_fmt(row['rvi'], row['unit'])} | {row['diff_pct']:+.1f}% | {lo:.3f}-{hi:.3f} | "
            f"{row['verdict']}{flag} |")


def markdown(report):
    p, s = report["provenance"], report["summary"]
    lines = [
        f"# FLASH perf v3: Neovim vs rvi ({p['rvi']['binary_rev'] or p['rvi']['version']})", "",
        f"- control: `{p['nvim']['path']}` ({p['nvim']['version']})",
        f"- candidate: `{p['rvi']['path']}` ({p['rvi']['version']}, binary_rev `{p['rvi']['binary_rev']}`)",
        f"- config: `{p['config']['path']}` rev `{p['config']['rev']}`; machine {p['machine']}; {p['date']}",
        f"- pairs: {report['pairs']}, rounds/scenario: {ROUNDS} (+1 warmup), "
        f"scenarios: {', '.join(report['scenarios'])}",
        f"- load average at start: {report['noise']['loadavg']}", "",
        "Noise context at start (`ps -Ao pcpu,comm -r | head -5`):", "", "```",
        report["noise"]["ps"].rstrip(), "```", "",
        "Values are pooled medians (latency also p95/p99) over all pairs; % diff is rvi vs nvim; "
        "CI is the 95% two-level paired bootstrap interval of rvi/nvim (seed fixed). "
        "Verdict needs the CI to exclude 1.0 and the difference to exceed the floor "
        "(p50 0.05 ms, tails/bulk 1 ms, memory 0.5 MiB, instructions 2%). Lower is better everywhere.", ""]
    for area in ("Memory", "Latency", "CPU cost"):
        lines += [f"## {area}", "", "| scenario | metric | nvim | rvi | diff | CI rvi/nvim | verdict |",
                  "|---|---|---:|---:|---:|---|---|"]
        lines += [_row_md(r) for r in s["rows"] if r["area"] == area]
        lines.append("")
    lines += ["## Memory drift across repeated rounds (leak indicator)", "",
              "| scenario | rounds | nvim KiB/round | rvi KiB/round | diff KiB/round | CI (rvi-nvim) | verdict | leak flag (> 0.5 MiB) |",
              "|---|---:|---:|---:|---:|---|---|---|"]
    for name, d in s["drift_bytes_per_round"].items():
        flags = ", ".join(e for e, f in d["leak_flag"].items() if f) or "none"
        lo, hi = d["diff_ci"]
        lines.append(f"| {name} | {d['rounds']} | {d['nvim'] / 1024:+.1f} | {d['rvi'] / 1024:+.1f} | "
                     f"{d['diff'] / 1024:+.1f} | {lo / 1024:+.1f}..{hi / 1024:+.1f} | {d['verdict']} | {flags} |")
    errors = [r for r in report["runs"] if "error" in r]
    lines += ["", "## Failures", ""] + ([f"- {r['editor']} pair {r['pair']} {r['scenario']}: {r['error']}"
                                        for r in errors] or ["none"])
    return "\n".join(lines) + "\n"


def print_table(summary):
    print(f"{'scenario':16} {'metric':34} {'nvim':>10} {'rvi':>10} {'diff':>8}  verdict")
    for row in summary["rows"]:
        if "error" in row:
            print(f"{row['scenario']:16} {row['metric']:34} {'':>10} {'':>10} {'':>8}  {row['error']}")
            continue
        print(f"{row['scenario']:16} {row['metric']:34} {_fmt(row['nvim'], row['unit']):>10} "
              f"{_fmt(row['rvi'], row['unit']):>10} {row['diff_pct']:>+7.1f}%  {row['verdict']}"
              f"{'  [tail flag]' if row.get('tail_flag') else ''}")
    if summary.get("drift_bytes_per_round"):
        print("\nDrift (KiB/round, 95% CI of rvi - nvim):")
        for name, d in summary["drift_bytes_per_round"].items():
            lo, hi = d["diff_ci"]
            print(f"{name:16} ({d['rounds']:2d} rounds)  nvim={d['nvim']/1024:+7.1f}  rvi={d['rvi']/1024:+7.1f}  "
                  f"diff={d['diff']/1024:+7.1f}  CI=[{lo/1024:+.1f}, {hi/1024:+.1f}]  {d['verdict']}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--nvim", type=Path, default=Path("/opt/homebrew/bin/nvim"))
    parser.add_argument("--rvi", type=Path, default=HERE.parents[2] / "rvim")
    parser.add_argument("--config", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True, help="JSON with provenance, raw samples, summary")
    parser.add_argument("--report", type=Path, help="also write the Markdown report here")
    parser.add_argument("--pairs", type=int, default=3)
    parser.add_argument("--only", help="comma-separated scenarios: " + ",".join(SCENARIOS))
    args = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("proc_pid_rusage is macOS-only")
    scenarios = args.only.split(",") if args.only else list(DEFAULT_SCENARIOS)
    unknown = set(scenarios) - set(SCENARIOS)
    if unknown or args.pairs < 1:
        parser.error(f"unknown scenarios {sorted(unknown)} or pairs < 1")
    ps = subprocess.run("ps -Ao pcpu,comm -r | head -5", shell=True, capture_output=True, text=True).stdout
    report = {"harness": "perf-v3", "pairs": args.pairs, "scenarios": scenarios, "rounds": ROUNDS,
              "noise": {"ps": ps, "loadavg": [round(x, 2) for x in os.getloadavg()]},
              "provenance": provenance(args.nvim, args.rvi, args.config), "runs": []}
    config = args.config.resolve()
    started = time.time()
    with tempfile.TemporaryDirectory() as tmp:
        project = Path(tmp) / "project"
        project.mkdir()
        write_project(project)
        k = 0
        for pair in range(1, args.pairs + 1):
            for scenario in scenarios:
                for editor in paired_order(k):
                    directory = Path(tmp) / f"{pair}-{scenario}-{editor}"
                    directory.mkdir()
                    run = {"editor": editor, "pair": pair, "scenario": scenario}
                    try:
                        trial(getattr(args, editor), config, project, directory, scenario, run)
                    except Exception as exc:  # keep going: a failed scenario is reported, not fatal
                        run["error"] = f"{type(exc).__name__}: {exc}"
                    report["runs"].append(run)
                    args.output.write_text(json.dumps(report) + "\n")
                    print(f"[{time.time() - started:6.0f}s] pair {pair} {scenario:15} {editor:4} "
                          + (run.get("error") or f"footprint after {run['memory']['after'] / MIB:.1f} MiB"),
                          flush=True)
                k += 1
    report["summary"] = summarize(report["runs"], scenarios)
    args.output.write_text(json.dumps(report) + "\n")
    if args.report:
        args.report.write_text(markdown(report))
    print_table(report["summary"])


if __name__ == "__main__":
    main()
