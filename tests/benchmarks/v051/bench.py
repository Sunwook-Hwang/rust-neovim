#!/usr/bin/env python3
"""v0.5.1 T-BENCH: release-deciding comparison of new vs v0.5.0 vs nvim 0.12.6 (Python 3 stdlib only).

Usage:
  bench.py --ed new=PATH --ed v050=PATH --ed nvim=PATH --config clean|user \\
           [--rows a,b] [--pairs 7] [--one-cpu] --out FILE.json
  bench.py --report FILE.json
  bench.py --self-test
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any, Callable

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

from rpc import (  # noqa: E402
    ONECPU_SRC,
    free_memory_mb,
    machine_load1,
    prepare_one_cpu,
)
from rows import ROWS, ROWS_BY_NAME, Fixtures, RowSpec, RunContext  # noqa: E402
from stats import (  # noqa: E402
    BUSY_KEY_P99_LIMIT_MS,
    HIGH_LOAD_THRESHOLD,
    RERUN_PAIRS,
    adaptive_repeat,
    evaluate_row,
    overall_verdict,
    pair_order,
    pair_slower_threshold,
    percentile,
)


def _git_short_rev(path: Path) -> str | None:
    try:
        out = subprocess.run(
            ["git", "-C", str(path), "rev-parse", "--short", "HEAD"],
            capture_output=True,
            text=True,
            timeout=5.0,
            check=True,
        )
        return out.stdout.strip() or None
    except Exception:
        return None


def _resolve_user_config(explicit: str | None) -> Path:
    if explicit:
        return Path(explicit).expanduser().resolve()
    env_cfg = os.environ.get("RVIM_BENCH_CONFIG")
    if env_cfg:
        return Path(env_cfg).expanduser().resolve()
    return (Path.home() / ".config" / "nvim").resolve()


def _parse_editors(raw_eds: list[str]) -> dict[str, Path]:
    editors: dict[str, Path] = {}
    for item in raw_eds:
        if "=" not in item:
            raise ValueError(f"--ed must be NAME=PATH (got {item!r})")
        name, raw_path = item.split("=", 1)
        name = name.strip()
        if not name or not raw_path:
            raise ValueError(f"--ed must be NAME=PATH (got {item!r})")
        if name in editors:
            raise ValueError(f"duplicate editor name: {name!r}")
        editors[name] = Path(raw_path).expanduser().resolve()
    return editors


def _measure_pairs(
    row: RowSpec,
    editor_names: list[str],
    n_pairs: int,
    measure_fn: Callable[[RowSpec, str, int], dict[str, Any]],
    sample_telemetry: Callable[[], tuple[float, float | None]],
) -> list[dict[str, Any]]:
    """Run 1 discarded warmup round (pair 0) plus `n_pairs` alternating measured pairs."""
    # Warmup round (pair 0): thrown away from stats.
    for ed_name in pair_order(editor_names, 0):
        try:
            measure_fn(row, ed_name, 0)
        except Exception:
            pass

    measured: list[dict[str, Any]] = []
    for pair_idx in range(1, n_pairs + 1):
        order = pair_order(editor_names, pair_idx)
        load1, free_mb = sample_telemetry()
        high_load = load1 > HIGH_LOAD_THRESHOLD
        results: dict[str, dict[str, Any]] = {}
        for ed_name in order:
            try:
                results[ed_name] = measure_fn(row, ed_name, pair_idx)
            except Exception as exc:
                results[ed_name] = {"error": f"{type(exc).__name__}: {exc}"}
        measured.append(
            {
                "pair": pair_idx,
                "order": order,
                "load1": load1,
                "free_mem_mb": free_mb,
                "high_load": high_load,
                "results": results,
            }
        )
    return measured


def run_row(
    row: RowSpec,
    editor_names: list[str],
    n_pairs: int,
    measure_fn: Callable[[RowSpec, str, int], dict[str, Any]],
    sample_telemetry: Callable[[], tuple[float, float | None]] = lambda: (machine_load1(), free_memory_mb()),
    candidate: str = "new",
    verbose: bool = True,
) -> dict[str, Any]:
    """Run one row, auto-rerunning once with 15 pairs if the initial verdict is UNSURE."""
    pairs_data = _measure_pairs(row, editor_names, n_pairs, measure_fn, sample_telemetry)
    result = evaluate_row(
        row.name,
        row.unit,
        editor_names,
        pairs_data,
        is_key_row=row.is_key_row,
        p99_limit_ms=row.p99_limit_ms,
        candidate=candidate,
        rerun_15=False,
    )
    if result["verdict"] == "UNSURE" and n_pairs < RERUN_PAIRS:
        if verbose:
            print(
                f"  [{row.name}] UNSURE ({result['reason']}); re-measuring once with {RERUN_PAIRS} pairs...",
                flush=True,
            )
        initial_summary = {
            "pairs_count": result["pairs_count"],
            "high_load_pairs": result["high_load_pairs"],
            "editors": result["editors"],
            "comparison": result["comparison"],
            "verdict": result["verdict"],
            "reason": result["reason"],
        }
        rerun_pairs = _measure_pairs(row, editor_names, RERUN_PAIRS, measure_fn, sample_telemetry)
        result = evaluate_row(
            row.name,
            row.unit,
            editor_names,
            rerun_pairs,
            is_key_row=row.is_key_row,
            p99_limit_ms=row.p99_limit_ms,
            candidate=candidate,
            rerun_15=True,
            initial_run=initial_summary,
        )
    return result


# ---------------------------------------------------------------------------
# Report formatting
# ---------------------------------------------------------------------------


def _fmt_num(val: float, unit: str) -> str:
    if unit == "MiB":
        return f"{val:.2f}"
    if val < 10.0:
        return f"{val:.2f}"
    return f"{val:.1f}"


def _fmt_editor_cell(row: dict[str, Any], ed_name: str) -> str:
    status = row.get("editor_status", {}).get(ed_name, "ok")
    ed_stats = row.get("editors", {}).get(ed_name)
    if status == "FAIL" or not ed_stats or "p50" not in ed_stats:
        return "FAIL"
    unit = row["unit"]
    p50 = _fmt_num(ed_stats["p50"], unit)
    lo = _fmt_num(ed_stats["min"], unit)
    hi = _fmt_num(ed_stats["max"], unit)
    if row.get("is_key_row") and "p99" in ed_stats:
        p99 = _fmt_num(ed_stats["p99"], unit)
        return f"{p50} p99={p99} [{lo}..{hi}]"
    return f"{p50} [{lo}..{hi}]"


def format_report(data: dict[str, Any]) -> str:
    editor_names: list[str] = list(data.get("editor_order") or data.get("editors", {}).keys())
    rows: dict[str, dict[str, Any]] = data.get("rows", {})
    total_hi_load = sum(r.get("high_load_pairs", 0) for r in rows.values())
    verdict = data.get("overall_verdict") or overall_verdict(rows)

    lines: list[str] = [
        f"v0.5.1 T-BENCH report | config={data.get('config')} | one_cpu={data.get('one_cpu')} "
        f"| pairs={data.get('pairs_requested')} | overall={verdict}",
    ]
    if data.get("one_cpu_desc"):
        lines.append(f"  one-cpu: {data['one_cpu_desc']}")
    if data.get("user_config"):
        uc = data["user_config"]
        lines.append(f"  user config: {uc.get('path')} (git {uc.get('git_rev') or 'n/a'})")
    for ed in editor_names:
        meta = data.get("editors", {}).get(ed, {})
        lines.append(f"  ed {ed}: {meta.get('path', '')}")
    lines.append(f"  pairs with load1 > {HIGH_LOAD_THRESHOLD:.0f}: {total_hi_load}")
    lines.append("")

    headers = ["row", "unit", *editor_names, "vs best", "pairs", "load>4", "verdict"]
    table_rows: list[list[str]] = []
    notes: list[str] = []

    for row_name, row in rows.items():
        cmp = row.get("comparison", {})
        if cmp.get("faster_baseline") and cmp.get("diff_pct") is not None:
            vs_best = f"{cmp['diff_pct']:+.1f}% ({cmp['faster_baseline']})"
            pair_str = f"{cmp['slower_pairs']}/{cmp['total_pairs']}"
        else:
            vs_best = "-"
            pair_str = f"0/{row.get('pairs_count', 0)}"
        verdict_str = row["verdict"] + (" (15p)" if row.get("rerun_15") else "")
        cells = [
            row_name,
            row["unit"],
            *(_fmt_editor_cell(row, ed) for ed in editor_names),
            vs_best,
            pair_str,
            str(row.get("high_load_pairs", 0)),
            verdict_str,
        ]
        table_rows.append(cells)
        if row.get("reason") or row.get("errors"):
            detail = row.get("reason", "")
            if row.get("errors"):
                err_tail = "; ".join(row["errors"][:3])
                detail = f"{detail} | errors: {err_tail}" if detail else f"errors: {err_tail}"
            notes.append(f"  - {row_name} [{row['verdict']}]: {detail}")

    widths = [max(len(headers[i]), *(len(r[i]) for r in table_rows)) if table_rows else len(headers[i]) for i in range(len(headers))]
    sep = " | "
    lines.append(sep.join(headers[i].ljust(widths[i]) for i in range(len(headers))))
    lines.append("-+-".join("-" * w for w in widths))
    for r in table_rows:
        lines.append(sep.join(r[i].ljust(widths[i]) for i in range(len(headers))))

    if notes:
        lines.append("")
        lines.append("Details:")
        lines.extend(notes)

    return "\n".join(lines) + "\n"


def _write_json(path: Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + f".tmp.{os.getpid()}")
    tmp.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    os.replace(tmp, path)


# ---------------------------------------------------------------------------
# Live benchmark driver
# ---------------------------------------------------------------------------


def run_benchmark(args: argparse.Namespace) -> int:
    editors = _parse_editors(args.ed or [])
    if not editors:
        raise SystemExit("error: at least one --ed NAME=PATH is required")
    for name, path in editors.items():
        if not path.is_file():
            raise SystemExit(f"error: editor {name!r} binary not found: {path}")
        if args.one_cpu and sys.platform == "darwin":
            with path.open("rb") as fh:
                if fh.read(2) == b"#!":
                    print(
                        f"warning: {name}={path} is a script; macOS SIP strips DYLD_INSERT_LIBRARIES on /bin/sh. "
                        f"Pass the Mach-O binary directly for --one-cpu.",
                        file=sys.stderr,
                    )

    if args.rows:
        selected_names = [r.strip() for r in args.rows.split(",") if r.strip()]
        unknown = [r for r in selected_names if r not in ROWS_BY_NAME]
        if unknown:
            raise SystemExit(
                f"error: unknown row(s): {', '.join(unknown)}\n"
                f"valid rows: {', '.join(ROWS_BY_NAME)}"
            )
        selected_rows = [ROWS_BY_NAME[r] for r in selected_names]
    else:
        selected_rows = list(ROWS)

    if args.pairs < 1:
        raise SystemExit("error: --pairs must be >= 1")

    user_cfg_src: Path | None = None
    user_cfg_meta: dict[str, Any] | None = None
    if args.config == "user":
        user_cfg_src = _resolve_user_config(args.user_config)
        if not user_cfg_src.is_dir():
            raise SystemExit(f"error: --config user directory not found: {user_cfg_src}")
        user_cfg_meta = {"path": str(user_cfg_src), "git_rev": _git_short_rev(user_cfg_src)}

    editor_names = list(editors.keys())
    started_ts = time.time()
    report_data: dict[str, Any] = {
        "schema_version": 1,
        "config": args.config,
        "one_cpu": bool(args.one_cpu),
        "one_cpu_desc": "",
        "pairs_requested": args.pairs,
        "editor_order": editor_names,
        "editors": {k: {"path": str(v)} for k, v in editors.items()},
        "user_config": user_cfg_meta,
        "started_at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "finished_at": None,
        "elapsed_s": 0.0,
        "high_load_pairs_total": 0,
        "overall_verdict": "ok",
        "rows": {},
    }

    with tempfile.TemporaryDirectory(prefix="v051-bench-") as td:
        tmp_root = Path(td)
        cmd_prefix: list[str] = []
        extra_env: dict[str, str] = {}
        if args.one_cpu:
            cmd_prefix, extra_env, desc = prepare_one_cpu(tmp_root)
            report_data["one_cpu_desc"] = desc

        fx = Fixtures(tmp_root / "fixtures")
        ctx = RunContext(
            fixtures=fx,
            config_mode=args.config,
            user_config_src=user_cfg_src,
            cmd_prefix=cmd_prefix,
            extra_env=extra_env,
        )
        runs_root = tmp_root / "runs"
        runs_root.mkdir(parents=True, exist_ok=True)
        run_seq = 0

        def measure_one(row: RowSpec, ed_name: str, pair_idx: int) -> dict[str, Any]:
            nonlocal run_seq
            run_seq += 1
            run_dir = runs_root / f"r{run_seq:04d}-{row.name}-{ed_name}-p{pair_idx}"
            run_dir.mkdir(parents=True, exist_ok=True)
            try:
                return row.runner(ctx, editors[ed_name], run_dir)
            finally:
                # Reclaim per-trial temp dirs immediately so disk usage stays tiny.
                import shutil

                shutil.rmtree(run_dir, ignore_errors=True)

        for row in selected_rows:
            t_row = time.monotonic()
            print(f"[{time.time() - started_ts:6.0f}s] running {row.name} ({args.pairs} pairs + warmup)...", flush=True)
            res = run_row(row, editor_names, args.pairs, measure_one, verbose=True)
            report_data["rows"][row.name] = res
            report_data["high_load_pairs_total"] = sum(
                r.get("high_load_pairs", 0) for r in report_data["rows"].values()
            )
            report_data["overall_verdict"] = overall_verdict(report_data["rows"])
            report_data["elapsed_s"] = round(time.time() - started_ts, 2)
            if args.out:
                _write_json(Path(args.out), report_data)
            print(
                f"  -> {row.name}: {res['verdict']} ({time.monotonic() - t_row:.1f}s)"
                + (f" [{res['reason']}]" if res.get("reason") else ""),
                flush=True,
            )

    report_data["finished_at"] = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    report_data["elapsed_s"] = round(time.time() - started_ts, 2)
    report_data["overall_verdict"] = overall_verdict(report_data["rows"])
    if args.out:
        _write_json(Path(args.out), report_data)

    print("")
    print(format_report(report_data), end="")
    return 1 if report_data["overall_verdict"] == "FAIL" else 0


# ---------------------------------------------------------------------------
# Self-test (synthetic numbers, no editor launched; registered in Makefile)
# ---------------------------------------------------------------------------


def run_self_test() -> int:
    # 1. Verify onecpu.c exists and interposes _SC_NPROCESSORS_ONLN.
    assert ONECPU_SRC.is_file(), f"missing {ONECPU_SRC}"
    onecpu_text = ONECPU_SRC.read_text(encoding="utf-8")
    assert "_SC_NPROCESSORS_ONLN" in onecpu_text and "__interpose" in onecpu_text

    # 2. Verify row catalog covers all required scenarios and 7-pair budget fits under 25 min.
    required_rows = {
        "start_empty", "start_2k", "start_20k", "start_worktrees",
        "key_normal", "key_insert", "scroll", "scroll_ts",
        "open_1mb", "open_10mb", "open_50mb",
        "undo_redo_1k", "term_10mb", "lsp_complete_3k",
        "search_300k", "sub_300k", "quickfix_20k",
        "mem_100_cycles", "yank_put",
        "busy_key_normal", "busy_key_insert",
    }
    assert set(ROWS_BY_NAME) == required_rows, sorted(set(ROWS_BY_NAME) ^ required_rows)
    assert sum(r.est_clean_s for r in ROWS) < 25 * 60
    assert sum(r.est_user_s for r in ROWS) < 25 * 60
    assert ROWS_BY_NAME["busy_key_normal"].p99_limit_ms == BUSY_KEY_P99_LIMIT_MS
    assert ROWS_BY_NAME["busy_key_insert"].p99_limit_ms == BUSY_KEY_P99_LIMIT_MS

    # 3. Verify pair order alternation and sign-test thresholds (6/7, 11/15).
    eds = ["new", "v050", "nvim"]
    assert pair_order(eds, 0) == ["new", "v050", "nvim"]
    assert pair_order(eds, 1) == ["new", "v050", "nvim"]
    assert pair_order(eds, 2) == ["nvim", "v050", "new"]
    assert pair_order(eds, 3) == ["new", "v050", "nvim"]
    assert pair_slower_threshold(7) == 6
    assert pair_slower_threshold(15) == 11

    # 4. Verify adaptive repeat (<5 ms repeats until >=20 ms; >=5 ms stays at 1 rep; cold probe discarded for both).
    calls_short: list[int] = []
    per_ms, reps, total_ms = adaptive_repeat(
        lambda n: (calls_short.append(n) or 0.0) + n * 1.0,
        min_single_ms=5.0,
        target_total_ms=20.0,
    )
    assert reps >= 20 and total_ms >= 20.0 and abs(per_ms - 1.0) < 1e-9, (per_ms, reps, total_ms)
    per_ms2, reps2, total_ms2 = adaptive_repeat(lambda n: n * 6.0, min_single_ms=5.0, target_total_ms=20.0)
    assert reps2 == 1 and abs(per_ms2 - 6.0) < 1e-9 and abs(total_ms2 - 6.0) < 1e-9
    # Cold-vs-warm parity across the 5 ms boundary: 5.5 ms cold / 4.0 ms warm == 4.9 ms cold / 4.0 ms warm.
    for cold in (4.9, 5.5):
        seen = {"n": 0}

        def _cold_then_warm(n: int, c: float = cold, s: dict[str, int] = seen) -> float:
            s["n"] += 1
            return c if s["n"] == 1 else n * 4.0

        pm, _, _ = adaptive_repeat(_cold_then_warm, min_single_ms=5.0, target_total_ms=20.0)
        assert abs(pm - 4.0) < 1e-9, (cold, pm)

    # 5. Warmup discard + alternating order + load1 > 4 marking + ok verdict.
    seen_calls: list[tuple[int, str]] = []
    load_seq = iter([1.2, 5.1, 2.0, 4.5, 1.0, 0.8, 1.5])

    def fake_ok(row: RowSpec, ed: str, pair_idx: int) -> dict[str, Any]:
        seen_calls.append((pair_idx, ed))
        if pair_idx == 0:
            return {"value": 9999.0, "reps": 1}  # Huge warmup outlier must be discarded.
        vals = {"new": 9.8, "v050": 10.0, "nvim": 10.5}
        return {"value": vals[ed], "reps": 1}

    res_ok = run_row(
        ROWS_BY_NAME["start_2k"],
        eds,
        7,
        fake_ok,
        sample_telemetry=lambda: (next(load_seq), 4096.0),
        verbose=False,
    )
    assert seen_calls[:3] == [(0, "new"), (0, "v050"), (0, "nvim")]
    assert seen_calls[3:6] == [(1, "new"), (1, "v050"), (1, "nvim")]
    assert seen_calls[6:9] == [(2, "nvim"), (2, "v050"), (2, "new")]
    assert res_ok["verdict"] == "ok" and not res_ok["rerun_15"]
    assert res_ok["editors"]["new"]["max"] == 9.8  # Warmup 9999.0 was discarded.
    assert res_ok["high_load_pairs"] == 2
    assert res_ok["comparison"]["faster_baseline"] == "v050"

    # 6. FAIL when >3% slower than FASTER of v050/nvim AND slower in >= 6/7 pairs.
    # Here nvim is faster (10.0) than v050 (15.0); new (10.5) is faster than v050 but >3% slower than nvim!
    def fake_fail(row: RowSpec, ed: str, pair_idx: int) -> dict[str, Any]:
        if pair_idx == 0:
            return {"value": 10.0, "reps": 1}
        if ed == "nvim":
            return {"value": 10.0, "reps": 1}
        if ed == "v050":
            return {"value": 15.0, "reps": 1}
        # Slower than nvim in 6 of 7 pairs, median 10.5 (+5% > +3%).
        return {"value": 9.9 if pair_idx == 7 else 10.5, "reps": 1}

    res_fail = run_row(
        ROWS_BY_NAME["open_10mb"],
        eds,
        7,
        fake_fail,
        sample_telemetry=lambda: (1.0, 4096.0),
        verbose=False,
    )
    assert res_fail["verdict"] == "FAIL" and not res_fail["rerun_15"]
    assert res_fail["comparison"]["faster_baseline"] == "nvim"
    assert res_fail["comparison"]["slower_pairs"] == 6

    # 7. UNSURE (only one of the two holds) -> triggers ONE automatic 15-pair rerun -> resolves to FAIL.
    phase = {"calls": 0}

    def fake_unsure_to_fail(row: RowSpec, ed: str, pair_idx: int) -> dict[str, Any]:
        if pair_idx == 0 and ed == "new":
            phase["calls"] += 1
        if phase["calls"] == 1:
            # Initial 7-pair run: new median 10.5 (+5% > 3%), but slower in only 4 of 7 pairs -> UNSURE!
            if ed == "new":
                return {"value": 10.5 if pair_idx <= 4 else 9.9, "reps": 1}
            return {"value": 10.0, "reps": 1}
        # 15-pair rerun: new is 10.5 in 12 of 15 pairs (>=11) -> FAIL!
        if ed == "new":
            return {"value": 10.5 if pair_idx <= 12 else 9.9, "reps": 1}
        return {"value": 10.0, "reps": 1}

    res_rerun_fail = run_row(
        ROWS_BY_NAME["search_300k"],
        eds,
        7,
        fake_unsure_to_fail,
        sample_telemetry=lambda: (1.0, 4096.0),
        verbose=False,
    )
    assert phase["calls"] == 2, f"expected exactly 1 rerun, got {phase['calls']} runs"
    assert res_rerun_fail["rerun_15"] is True and res_rerun_fail["pairs_count"] == 15
    assert res_rerun_fail["initial_run"]["verdict"] == "UNSURE"
    assert res_rerun_fail["verdict"] == "FAIL"

    # 8. UNSURE that stays UNSURE after 15 pairs MUST NOT rerun a second time!
    phase2 = {"calls": 0}

    def fake_still_unsure(row: RowSpec, ed: str, pair_idx: int) -> dict[str, Any]:
        if pair_idx == 0 and ed == "new":
            phase2["calls"] += 1
        # Slower in ALL pairs (7/7 then 15/15), but only +1% slower (<= 3%) -> UNSURE both times!
        return {"value": 10.1 if ed == "new" else 10.0, "reps": 1}

    res_unsure = run_row(
        ROWS_BY_NAME["quickfix_20k"],
        eds,
        7,
        fake_still_unsure,
        sample_telemetry=lambda: (1.0, 4096.0),
        verbose=False,
    )
    assert phase2["calls"] == 2, f"must rerun only once, got {phase2['calls']}"
    assert res_unsure["rerun_15"] is True and res_unsure["verdict"] == "UNSURE"

    # 8b. Explicit --pairs 15 staying UNSURE must not trigger another 15-pair rerun.
    phase3 = {"calls": 0}

    def fake_unsure_15(row: RowSpec, ed: str, pair_idx: int) -> dict[str, Any]:
        if pair_idx == 0 and ed == "new":
            phase3["calls"] += 1
        return {"value": 10.1 if ed == "new" else 10.0, "reps": 1}

    res_unsure_15 = run_row(
        ROWS_BY_NAME["quickfix_20k"],
        eds,
        15,
        fake_unsure_15,
        sample_telemetry=lambda: (1.0, 4096.0),
        verbose=False,
    )
    assert phase3["calls"] == 1 and res_unsure_15["rerun_15"] is False and res_unsure_15["verdict"] == "UNSURE"

    # 9. Busy key row p99 <= 16 ms rule + p99 printed for ALL editors (new, v050, nvim).
    def fake_busy_p99_fail(row: RowSpec, ed: str, pair_idx: int) -> dict[str, Any]:
        if ed == "new":
            # Fast median (2.0 ms), but tail spike at 18.5 ms -> p99 > 16 ms -> FAIL!
            samples = [2.0] * 39 + [18.5]
        elif ed == "v050":
            samples = [3.0] * 39 + [12.0]
        else:
            samples = [4.0] * 39 + [14.0]
        return {"value": percentile(samples, 50.0), "samples": samples, "reps": len(samples)}

    res_busy = run_row(
        ROWS_BY_NAME["busy_key_insert"],
        eds,
        7,
        fake_busy_p99_fail,
        sample_telemetry=lambda: (1.0, 4096.0),
        verbose=False,
    )
    assert res_busy["verdict"] == "FAIL"
    assert res_busy["comparison"]["p99_exceeded"] is True
    assert res_busy["editors"]["new"]["p99"] == 18.5
    assert res_busy["editors"]["v050"]["p99"] == 12.0
    assert res_busy["editors"]["nvim"]["p99"] == 14.0

    # 10. Editor error/timeout is a FAIL for that editor and NEVER a missing line.
    def fake_new_timeout(row: RowSpec, ed: str, pair_idx: int) -> dict[str, Any]:
        if ed == "new" and pair_idx == 3:
            raise TimeoutError("no answer in 30s")
        return {"value": 10.0, "reps": 1}

    res_new_err = run_row(
        ROWS_BY_NAME["term_10mb"],
        eds,
        7,
        fake_new_timeout,
        sample_telemetry=lambda: (1.0, 4096.0),
        verbose=False,
    )
    assert res_new_err["verdict"] == "FAIL"
    assert res_new_err["editor_status"]["new"] == "FAIL"
    assert res_new_err["editor_status"]["v050"] == "ok"

    def fake_nvim_timeout(row: RowSpec, ed: str, pair_idx: int) -> dict[str, Any]:
        if ed == "nvim" and pair_idx >= 1:
            raise TimeoutError("nvim hung")
        return {"value": 10.0 if ed == "v050" else 9.5, "reps": 1}

    res_base_err = run_row(
        ROWS_BY_NAME["lsp_complete_3k"],
        eds,
        7,
        fake_nvim_timeout,
        sample_telemetry=lambda: (1.0, 4096.0),
        verbose=False,
    )
    assert res_base_err["verdict"] == "ok"
    assert res_base_err["editor_status"]["nvim"] == "FAIL"
    assert res_base_err["editor_status"]["new"] == "ok"
    assert res_base_err["comparison"]["faster_baseline"] == "v050"

    # 10b. All baselines failing MUST fail the row (never false PASS with zero comparison).
    def fake_all_base_err(row: RowSpec, ed: str, pair_idx: int) -> dict[str, Any]:
        if ed != "new" and pair_idx >= 1:
            raise TimeoutError(f"{ed} hung")
        return {"value": 10.0, "reps": 1}

    res_all_base_err = run_row(
        ROWS_BY_NAME["lsp_complete_3k"],
        eds,
        7,
        fake_all_base_err,
        sample_telemetry=lambda: (1.0, 4096.0),
        verbose=False,
    )
    assert res_all_base_err["verdict"] == "FAIL"
    assert "all baselines failed" in res_all_base_err["reason"]

    # 10c. NaN or non-positive measurements MUST fail the editor (never silent pass).
    for bad_val in (float("nan"), 0.0, -1.0):
        res_bad = run_row(
            ROWS_BY_NAME["open_1mb"],
            eds,
            7,
            lambda _r, ed, _p, bv=bad_val: {"value": bv if ed == "new" else 10.0, "reps": 1},
            sample_telemetry=lambda: (1.0, 4096.0),
            verbose=False,
        )
        assert res_bad["verdict"] == "FAIL" and res_bad["editor_status"]["new"] == "FAIL", (bad_val, res_bad)

    # 11. JSON round-trip, --report rendering (incl. p99 for v050/nvim & FAIL cell), and exit codes.
    payload_fail = {
        "schema_version": 1,
        "config": "clean",
        "one_cpu": True,
        "one_cpu_desc": "synthetic",
        "pairs_requested": 7,
        "editor_order": eds,
        "editors": {e: {"path": f"/fake/{e}"} for e in eds},
        "high_load_pairs_total": 2,
        "rows": {
            "start_2k": res_ok,
            "busy_key_insert": res_busy,
            "term_10mb": res_new_err,
            "lsp_complete_3k": res_base_err,
            "quickfix_20k": res_unsure,
        },
        "overall_verdict": "FAIL",
    }
    with tempfile.TemporaryDirectory(prefix="v051-bench-selftest-") as td:
        jf = Path(td) / "out.json"
        _write_json(jf, payload_fail)
        loaded = json.loads(jf.read_text(encoding="utf-8"))
        text = format_report(loaded)
        assert "pairs with load1 > 4: 2" in text
        # Verify p99 printed for new, v050, and nvim on busy key row.
        busy_line = [ln for ln in text.splitlines() if ln.startswith("busy_key_insert ")][0]
        assert "p99=18.5" in busy_line and "p99=12.0" in busy_line and "p99=14.0" in busy_line, busy_line
        # Verify failed editor cells are shown as FAIL, never missing.
        term_line = [ln for ln in text.splitlines() if ln.startswith("term_10mb ")][0]
        lsp_line = [ln for ln in text.splitlines() if ln.startswith("lsp_complete_3k ")][0]
        assert "FAIL" in term_line and "FAIL" in lsp_line
        assert report_file(jf, silent=True) == 1

        # All-ok / unsure JSON exits 0.
        payload_ok = dict(payload_fail)
        payload_ok["rows"] = {"start_2k": res_ok, "quickfix_20k": res_unsure}
        payload_ok["overall_verdict"] = overall_verdict(payload_ok["rows"])
        assert payload_ok["overall_verdict"] == "UNSURE"
        jf_ok = Path(td) / "ok.json"
        _write_json(jf_ok, payload_ok)
        assert report_file(jf_ok, silent=True) == 0

    print("v051_bench: self-test ok")
    return 0


def report_file(path: Path, silent: bool = False) -> int:
    data = json.loads(path.read_text(encoding="utf-8"))
    text = format_report(data)
    if not silent:
        print(text, end="")
    verdict = overall_verdict(data.get("rows", {}))
    return 1 if verdict == "FAIL" else 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--ed", action="append", metavar="NAME=PATH", help="Editor binary (e.g. --ed new=PATH)")
    parser.add_argument("--config", choices=("clean", "user"), default="clean", help="Editor config mode")
    parser.add_argument("--user-config", metavar="DIR", help="Explicit config directory for --config user")
    parser.add_argument("--rows", metavar="a,b", help="Comma-separated subset of rows to run")
    parser.add_argument("--pairs", type=int, default=7, help="Measured pairs per row (default: 7)")
    parser.add_argument("--out", metavar="FILE.json", help="Write JSON results to FILE.json")
    parser.add_argument("--report", metavar="FILE.json", help="Print report from an existing JSON file")
    parser.add_argument("--one-cpu", action="store_true", help="Restrict all editors to 1 CPU")
    parser.add_argument("--self-test", action="store_true", help="Run synthetic verdict/stats self-test")
    parser.add_argument("--list-rows", action="store_true", help="List available rows and exit")
    args = parser.parse_args(argv)

    if args.self_test:
        return run_self_test()
    if args.list_rows:
        for r in ROWS:
            print(f"{r.name:18} {r.unit:3}  clean~{r.est_clean_s:4.0f}s  user~{r.est_user_s:4.0f}s  {r.description}")
        print(
            f"Total est (7 pairs): clean ~{sum(r.est_clean_s for r in ROWS)/60:.1f} min, "
            f"user ~{sum(r.est_user_s for r in ROWS)/60:.1f} min"
        )
        return 0
    if args.report:
        return report_file(Path(args.report))
    return run_benchmark(args)


if __name__ == "__main__":
    raise SystemExit(main())
