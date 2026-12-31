#!/usr/bin/env python3
"""Collect and analyze per-key stage timestamps (REOVIM_KEY_TRACE) for typing tail attribution.

Usage:
  # Analyze an existing JSONL trace:
  python3 scripts/key_trace_analyze.py --trace /tmp/key-trace.jsonl

  # Run perf-v3 insert_ts or long_session with REOVIM_KEY_TRACE enabled and print breakdown:
  python3 scripts/key_trace_analyze.py \
      --scenario insert_ts \
      --rvi ./build/reovim/bin/nvim \
      --config ~/.config/nvim
"""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

STAGES = (
    "queue_wait_ns",
    "edit_ns",
    "on_bytes_ns",
    "ts_parse_ns",
    "decor_line_ns",
    "ui_flush_ns",
    "total_ns",
)


def percentile(sorted_vals: list[float], pct: float) -> float:
    if not sorted_vals:
        return 0.0
    idx = min(len(sorted_vals) - 1, max(0, int(round((pct / 100.0) * (len(sorted_vals) - 1)))))
    return sorted_vals[idx]


def analyze_records(records: list[dict]) -> dict:
    # Filter to keys that actually entered insert edit or triggered a flush.
    edit_records = [r for r in records if r.get("edit_ns", 0) > 0]
    target = edit_records if edit_records else records
    summary: dict[str, dict[str, float]] = {}
    for stage in STAGES:
        vals_ms = sorted(r.get(stage, 0) / 1e6 for r in target)
        summary[stage[:-3] + "_ms"] = {
            "p50": round(percentile(vals_ms, 50), 4),
            "p95": round(percentile(vals_ms, 95), 4),
            "p99": round(percentile(vals_ms, 99), 4),
            "max": round(vals_ms[-1] if vals_ms else 0.0, 4),
        }
    slowest = sorted(target, key=lambda r: r.get("total_ns", 0), reverse=True)[:10]
    top10 = [
        {
            "seq": r["seq"],
            "total_ms": round(r.get("total_ns", 0) / 1e6, 4),
            "queue_wait_ms": round(r.get("queue_wait_ns", 0) / 1e6, 4),
            "edit_ms": round(r.get("edit_ns", 0) / 1e6, 4),
            "on_bytes_ms": round(r.get("on_bytes_ns", 0) / 1e6, 4),
            "ts_parse_ms": round(r.get("ts_parse_ns", 0) / 1e6, 4),
            "decor_line_ms": round(r.get("decor_line_ns", 0) / 1e6, 4),
            "ui_flush_ms": round(r.get("ui_flush_ns", 0) / 1e6, 4),
            "counts": {
                "on_bytes": r.get("on_bytes_n", 0),
                "ts_parse": r.get("ts_parse_n", 0),
                "decor_line": r.get("decor_line_n", 0),
            },
        }
        for r in slowest
    ]
    return {
        "total_records": len(records),
        "edit_records": len(edit_records),
        "stages_ms": summary,
        "top10_slowest": top10,
    }


def print_report(report: dict) -> None:
    print(
        f"Key trace: {report['total_records']} total records "
        f"({report['edit_records']} insert-edit records)"
    )
    print(f"{'stage':<16} {'p50 ms':>9} {'p95 ms':>9} {'p99 ms':>9} {'max ms':>9}")
    for name, stats in report["stages_ms"].items():
        print(
            f"{name:<16} {stats['p50']:9.4f} {stats['p95']:9.4f} "
            f"{stats['p99']:9.4f} {stats['max']:9.4f}"
        )
    if report["top10_slowest"]:
        print("\nTop slowest keys:")
        for row in report["top10_slowest"]:
            print(
                f"  seq={row['seq']:>4} total={row['total_ms']:.3f}ms "
                f"(q={row['queue_wait_ms']:.3f} edit={row['edit_ms']:.3f} "
                f"on_bytes={row['on_bytes_ms']:.3f}x{row['counts']['on_bytes']} "
                f"ts={row['ts_parse_ms']:.3f}x{row['counts']['ts_parse']} "
                f"decor={row['decor_line_ms']:.3f}x{row['counts']['decor_line']} "
                f"flush={row['ui_flush_ms']:.3f})"
            )


def run_perf_v3_collection(args: argparse.Namespace, trace_path: Path) -> None:
    root = Path(__file__).resolve().parents[1]
    perf_v3 = root / "tests/benchmarks/perf-v3/perf_v3.py"
    cmd = [
        sys.executable,
        str(perf_v3),
        "--pairs",
        "1",
        "--only",
        args.scenario,
        "--rvi",
        str(Path(args.rvi).resolve()),
    ]
    if args.nvim:
        cmd.extend(["--nvim", str(Path(args.nvim).resolve())])
    if args.config:
        cmd.extend(["--config", str(Path(args.config).resolve())])
    env = os.environ | {"REOVIM_KEY_TRACE": str(trace_path)}
    subprocess.run(cmd, env=env, check=True)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--trace", type=Path, help="Existing JSONL trace file to analyze")
    parser.add_argument(
        "--scenario",
        choices=("insert_ts", "long_session"),
        help="Run perf-v3 scenario with REOVIM_KEY_TRACE enabled",
    )
    parser.add_argument("--rvi", type=Path, help="Path to rvi binary (for --scenario)")
    parser.add_argument("--nvim", type=Path, help="Path to nvim binary (for --scenario)")
    parser.add_argument("--config", type=Path, help="Path to nvim config dir (for --scenario)")
    parser.add_argument("--json", type=Path, help="Optional JSON output path")
    args = parser.parse_args()

    if args.trace is None and args.scenario is None:
        parser.error("Provide either --trace or --scenario")

    if args.trace is not None:
        trace_path = args.trace
        if args.scenario:
            if not args.rvi:
                parser.error("--rvi is required with --scenario")
            run_perf_v3_collection(args, trace_path)
    else:
        if not args.rvi:
            parser.error("--rvi is required with --scenario")
        tmp = tempfile.NamedTemporaryFile(prefix="rvi-key-trace-", suffix=".jsonl", delete=False)
        tmp.close()
        trace_path = Path(tmp.name)
        run_perf_v3_collection(args, trace_path)

    records = [json.loads(line) for line in trace_path.read_text().splitlines() if line.strip()]
    report = analyze_records(records)
    print_report(report)
    if args.json:
        args.json.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
