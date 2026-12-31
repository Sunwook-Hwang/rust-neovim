# make-test: skip (imported by tests/benchmarks/v051/bench.py)
"""Pure statistics, pair ordering, adaptive repeat, and release verdict rules for v0.5.1 T-BENCH."""

from __future__ import annotations

import math
import statistics
import time
from typing import Any, Callable

SLOW_RATIO = 1.03
HIGH_LOAD_THRESHOLD = 4.0
BUSY_KEY_P99_LIMIT_MS = 16.0
RERUN_PAIRS = 15
MIN_SAMPLE_MS = 5.0
TARGET_BATCH_MS = 20.0
SIGN_TEST_ALPHA = 0.0625  # Exact match to 6/7: P(Binomial(7, 0.5) >= 6) = 8/128 = 0.0625.


def percentile(values: list[float], p: float) -> float:
    """Nearest-rank percentile for p in (0, 100]; p=50 uses standard median."""
    if not values:
        raise ValueError("percentile requires at least one value")
    if p == 50.0:
        return float(statistics.median(values))
    ordered = sorted(values)
    idx = max(0, math.ceil(len(ordered) * (p / 100.0)) - 1)
    return float(ordered[min(idx, len(ordered) - 1)])


def summarize_values(values: list[float], include_p99: bool = False) -> dict[str, Any]:
    """Return p50, min, max, n, and optionally p99."""
    if not values:
        raise ValueError("cannot summarize empty values")
    out: dict[str, Any] = {
        "p50": percentile(values, 50.0),
        "min": float(min(values)),
        "max": float(max(values)),
        "n": len(values),
    }
    if include_p99:
        out["p99"] = percentile(values, 99.0)
    return out


def pair_order(editors: list[str], pair_index: int) -> list[str]:
    """Editor execution order for a pair: warmup (0) uses original order; pairs turn around each round."""
    if pair_index <= 0 or pair_index % 2 == 1:
        return list(editors)
    return list(reversed(editors))


def pair_slower_threshold(n_pairs: int) -> int:
    """Smallest k such that P(Binomial(n_pairs, 0.5) >= k) <= 0.0625 (6 for 7 pairs, 11 for 15 pairs)."""
    if n_pairs <= 0:
        return 1
    denom = 1 << n_pairs
    for k in range(1, n_pairs + 1):
        tail = sum(math.comb(n_pairs, i) for i in range(k, n_pairs + 1))
        if tail / denom <= SIGN_TEST_ALPHA + 1e-12:
            return k
    return n_pairs


def adaptive_repeat(
    run_once: Callable[[int], float],
    min_single_ms: float = MIN_SAMPLE_MS,
    target_total_ms: float = TARGET_BATCH_MS,
    max_reps: int = 4096,
) -> tuple[float, int, float]:
    """Probe once (discarded warmup), then time `run_once(reps)` (repeating to >= target_total_ms if < min_single_ms).

    `run_once(reps)` runs `reps` iterations and returns the total elapsed milliseconds for those reps.
    Returns `(per_op_ms, reps, total_ms)`.
    """
    probe_ms = float(run_once(1))
    if probe_ms < min_single_ms:
        per_op = max(probe_ms, 0.005)
        reps = min(max(2, math.ceil((target_total_ms * 1.25) / per_op)), max_reps)
        total_ms = float(run_once(reps))
        while total_ms < target_total_ms and reps < max_reps:
            per_op = max(total_ms / reps, 0.005)
            est = max(reps * 2, math.ceil((target_total_ms * 1.25) / per_op))
            reps = min(est, max_reps)
            total_ms = float(run_once(reps))
    else:
        reps = 1
        total_ms = float(run_once(1))
    return total_ms / reps, reps, total_ms


def measure_wall_adaptive(
    op: Callable[[], None],
    reset: Callable[[], None] | None = None,
    min_single_ms: float = MIN_SAMPLE_MS,
    target_total_ms: float = TARGET_BATCH_MS,
    max_reps: int = 4096,
) -> tuple[float, int, float]:
    """Host-side adaptive repeat wrapper using perf_counter_ns (for self-test and host-timed ops)."""

    def run_n(n: int) -> float:
        total_ns = 0
        for _ in range(n):
            t0 = time.perf_counter_ns()
            op()
            total_ns += time.perf_counter_ns() - t0
            if reset is not None:
                reset()
        return total_ns / 1e6

    return adaptive_repeat(run_n, min_single_ms, target_total_ms, max_reps)


def evaluate_row(
    name: str,
    unit: str,
    editor_names: list[str],
    pairs_data: list[dict[str, Any]],
    *,
    is_key_row: bool = False,
    p99_limit_ms: float | None = None,
    candidate: str = "new",
    slow_ratio: float = SLOW_RATIO,
    rerun_15: bool = False,
    initial_run: dict[str, Any] | None = None,
) -> dict[str, Any]:
    """Summarize measured pairs (warmup excluded) and compute release verdict (ok / UNSURE / FAIL).

    Any editor that hits an error or timeout on a row is marked FAIL for that editor (never omitted).
    """
    measured = [p for p in pairs_data if p.get("pair", 0) > 0]
    high_load_pairs = sum(1 for p in measured if p.get("high_load", False))

    editors_summary: dict[str, dict[str, Any]] = {}
    editor_status: dict[str, str] = {}
    editor_errors: dict[str, list[str]] = {}
    all_errors: list[str] = []

    for ed in editor_names:
        pair_vals: list[float] = []
        pooled_samples: list[float] = []
        ed_errs: list[str] = []
        for p in measured:
            res = p.get("results", {}).get(ed)
            if not isinstance(res, dict):
                ed_errs.append(f"pair {p['pair']}: missing result")
                continue
            if "error" in res:
                ed_errs.append(f"pair {p['pair']}: {res['error']}")
                continue
            try:
                val = float(res["value"])
            except (KeyError, TypeError, ValueError):
                ed_errs.append(f"pair {p['pair']}: missing or non-numeric value")
                continue
            if not math.isfinite(val) or val <= 0.0:
                ed_errs.append(f"pair {p['pair']}: invalid measurement {val!r}")
                continue
            if is_key_row and res.get("samples"):
                bad_sample = False
                converted: list[float] = []
                for x in res["samples"]:
                    try:
                        fx = float(x)
                    except (TypeError, ValueError):
                        ed_errs.append(f"pair {p['pair']}: non-numeric key sample {x!r}")
                        bad_sample = True
                        break
                    if not math.isfinite(fx) or fx <= 0.0:
                        ed_errs.append(f"pair {p['pair']}: invalid key sample {fx!r}")
                        bad_sample = True
                        break
                    converted.append(fx)
                if bad_sample:
                    continue
                pooled_samples.extend(converted)
            pair_vals.append(val)

        editor_errors[ed] = ed_errs
        all_errors.extend(f"{ed} {err}" for err in ed_errs)

        if is_key_row and pooled_samples:
            summary = summarize_values(pooled_samples, include_p99=True)
            summary["pair_p50_min"] = float(min(pair_vals))
            summary["pair_p50_max"] = float(max(pair_vals))
            editors_summary[ed] = summary
        elif pair_vals:
            editors_summary[ed] = summarize_values(pair_vals, include_p99=is_key_row)

        if ed_errs or ed not in editors_summary:
            editor_status[ed] = "FAIL"
            if ed not in editors_summary:
                editors_summary[ed] = {"status": "FAIL", "error": ed_errs[0] if ed_errs else "no samples"}
            else:
                editors_summary[ed]["status"] = "FAIL"
                editors_summary[ed]["error"] = ed_errs[0]
        else:
            editor_status[ed] = "ok"
            editors_summary[ed]["status"] = "ok"

    # Healthy baselines for comparison (editors without errors/timeouts).
    healthy_baselines = [
        e for e in editor_names if e != candidate and editor_status.get(e) == "ok" and "p50" in editors_summary[e]
    ]
    failed_baselines = [e for e in editor_names if e != candidate and editor_status.get(e) == "FAIL"]
    cand_ok = editor_status.get(candidate) == "ok" and "p50" in editors_summary.get(candidate, {})
    cand_stats = editors_summary.get(candidate, {})

    p99_exceeded = False
    if p99_limit_ms is not None and "p99" in cand_stats:
        p99_exceeded = cand_stats["p99"] > p99_limit_ms

    comparison: dict[str, Any] = {
        "candidate": candidate,
        "faster_baseline": None,
        "diff_pct": None,
        "median_slower": False,
        "slower_pairs": 0,
        "total_pairs": 0,
        "pair_threshold": 0,
        "pairs_slower": False,
        "p99_limit_ms": p99_limit_ms,
        "p99_exceeded": p99_exceeded,
    }

    reasons: list[str] = []
    if not cand_ok:
        verdict = "FAIL"
        err_msg = editor_errors.get(candidate, ["no valid samples"])[0]
        reasons.append(f"{candidate} failed ({err_msg})")
    elif not healthy_baselines:
        if failed_baselines:
            verdict = "FAIL"
            if p99_exceeded:
                reasons.append(f"p99 {cand_stats['p99']:.2f} ms > {p99_limit_ms:.1f} ms")
            reasons.append("all baselines failed: " + ", ".join(failed_baselines))
        elif p99_exceeded:
            verdict = "FAIL"
            reasons.append(f"p99 {cand_stats['p99']:.2f} ms > {p99_limit_ms:.1f} ms")
        else:
            verdict = "ok"
            reasons.append("no baseline editor provided")
    else:
        faster_base = min(healthy_baselines, key=lambda b: editors_summary[b]["p50"])
        base_p50 = editors_summary[faster_base]["p50"]
        cand_p50 = cand_stats["p50"]
        diff_pct = ((cand_p50 - base_p50) / base_p50 * 100.0) if base_p50 > 0 else 0.0
        median_slower = (base_p50 > 0) and (cand_p50 > base_p50 * slow_ratio)

        valid_pairs = [
            p
            for p in measured
            if candidate in p.get("results", {})
            and faster_base in p.get("results", {})
            and "error" not in p["results"][candidate]
            and "error" not in p["results"][faster_base]
        ]
        slower_pairs = sum(
            1
            for p in valid_pairs
            if float(p["results"][candidate]["value"]) > float(p["results"][faster_base]["value"])
        )
        total_pairs = len(valid_pairs)
        threshold = pair_slower_threshold(total_pairs)
        pairs_slower = total_pairs > 0 and slower_pairs >= threshold

        comparison.update(
            {
                "faster_baseline": faster_base,
                "diff_pct": diff_pct,
                "median_slower": median_slower,
                "slower_pairs": slower_pairs,
                "total_pairs": total_pairs,
                "pair_threshold": threshold,
                "pairs_slower": pairs_slower,
            }
        )

        if p99_exceeded:
            reasons.append(f"p99 {cand_stats['p99']:.2f} ms > {p99_limit_ms:.1f} ms")
        if median_slower and pairs_slower:
            reasons.append(
                f"{diff_pct:+.1f}% vs {faster_base} and slower in {slower_pairs}/{total_pairs} pairs"
            )
            verdict = "FAIL"
        elif p99_exceeded:
            verdict = "FAIL"
        elif median_slower or pairs_slower:
            which = (
                f"median {diff_pct:+.1f}% > +3% but only {slower_pairs}/{total_pairs} pairs slower"
                if median_slower
                else f"slower in {slower_pairs}/{total_pairs} pairs but median {diff_pct:+.1f}% <= +3%"
            )
            reasons.append(which)
            verdict = "UNSURE"
        else:
            verdict = "ok"

        if failed_baselines:
            reasons.append("baseline FAIL: " + ", ".join(failed_baselines))

    result: dict[str, Any] = {
        "name": name,
        "unit": unit,
        "is_key_row": is_key_row,
        "p99_limit_ms": p99_limit_ms,
        "warmup_discarded": True,
        "pairs_count": len(measured),
        "rerun_15": rerun_15,
        "high_load_pairs": high_load_pairs,
        "editor_status": editor_status,
        "editors": editors_summary,
        "comparison": comparison,
        "verdict": verdict,
        "reason": "; ".join(reasons),
        "errors": all_errors,
        "pairs": measured,
    }
    if initial_run is not None:
        result["initial_run"] = initial_run
    return result


def overall_verdict(rows: dict[str, dict[str, Any]]) -> str:
    """FAIL if any row fails, else UNSURE if any row remains unsure, else ok."""
    verdicts = {r["verdict"] for r in rows.values()}
    if "FAIL" in verdicts:
        return "FAIL"
    if "UNSURE" in verdicts:
        return "UNSURE"
    return "ok"
