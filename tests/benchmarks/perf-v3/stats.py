"""Paired comparison statistics for perf v3 (pure Python, no editor needed).

Every metric is stored per editor as a list of runs, each run a list of samples
(one value for per-run scalars such as footprint, many for key latencies). Runs
are aligned by pair index, so run i of nvim and run i of rvi were measured
back to back.

Point estimate: the statistic (median / p95 / p99) of all pooled samples.
CI: two-level paired bootstrap of rvi/nvim - resample pair indices with
replacement (the same indices for both editors), then samples within each picked
run - with a fixed seed, so the same data always gives the same interval.
"""
import random

from harness import percentile

SEED = 20261125
ROUNDS = 2000

# Absolute floors a difference must exceed to get a better/worse verdict.
FLOORS = {"p50": ("ms", 0.05), "p95": ("ms", 1.0), "p99": ("ms", 1.0), "bulk": ("ms", 1.0),
          "memory": ("bytes", 0.5 * 2 ** 20), "instructions": ("rel", 0.02)}


def statistic(kind):
    if kind in ("p95", "p99"):
        return lambda values: percentile(values, int(kind[1:]))
    return lambda values: percentile(values, 50)  # median (nearest rank, lower)


def pooled(runs):
    return [v for run in runs for v in run]


def bootstrap_ratio_ci(nvim_runs, rvi_runs, stat, rounds=ROUNDS, seed=SEED, level=0.95):
    """95% CI of stat(rvi)/stat(nvim) under the two-level paired bootstrap."""
    assert len(nvim_runs) == len(rvi_runs) and nvim_runs, "runs must be paired"
    rng = random.Random(seed)
    pairs = len(nvim_runs)
    ratios = []
    for _ in range(rounds):
        picks = [rng.randrange(pairs) for _ in range(pairs)]
        sides = []
        for runs in (nvim_runs, rvi_runs):
            values = []
            for i in picks:
                values.extend(rng.choices(runs[i], k=len(runs[i])))
            sides.append(stat(values))
        if sides[0] > 0:
            ratios.append(sides[1] / sides[0])
    ratios.sort()
    lo = ratios[int((1 - level) / 2 * len(ratios))]
    hi = ratios[min(len(ratios) - 1, int((1 + level) / 2 * len(ratios)))]
    return lo, hi


def verdict(nvim, rvi, ci, floor_kind):
    """'rvi better' / 'rvi worse' only if the CI excludes 1.0 AND the floor is exceeded."""
    unit, floor = FLOORS[floor_kind]
    diff = rvi - nvim
    big = abs(diff / nvim) > floor if unit == "rel" else abs(diff) > floor
    if big and ci[1] < 1.0 and diff < 0:
        return "rvi better"
    if big and ci[0] > 1.0 and diff > 0:
        return "rvi worse"
    return "within noise"


def compare_metric(nvim_runs, rvi_runs, kind, floor_kind=None):
    """Row for one metric: pooled statistic per editor, % diff, CI of ratio, verdict."""
    stat = statistic(kind)
    n, r = stat(pooled(nvim_runs)), stat(pooled(rvi_runs))
    ci = bootstrap_ratio_ci(nvim_runs, rvi_runs, stat)
    return {"nvim": n, "rvi": r, "diff_pct": (r - n) / n * 100.0 if n else None,
            "ratio_ci": list(ci),
            # one pair has no between-run spread: report it, never call it a difference
            "verdict": verdict(n, r, ci, floor_kind or kind) if len(nvim_runs) > 1 else "n/a (1 pair)",
            "per_run": {"nvim": [stat(run) for run in nvim_runs], "rvi": [stat(run) for run in rvi_runs]}}


def slope(values):
    """Least-squares slope per step (leak indicator across repeated cycles)."""
    n = len(values)
    if n < 2:
        return 0.0
    mx, my = (n - 1) / 2, sum(values) / n
    return sum((i - mx) * (v - my) for i, v in enumerate(values)) / sum((i - mx) ** 2 for i in range(n))


def bootstrap_diff_ci(nvim_runs, rvi_runs, stat, rounds=ROUNDS, seed=SEED, level=0.95):
    """95% CI of stat(rvi) - stat(nvim) under the two-level paired bootstrap (safe for <= 0 values)."""
    assert len(nvim_runs) == len(rvi_runs) and nvim_runs, "runs must be paired"
    rng = random.Random(seed)
    pairs = len(nvim_runs)
    diffs = []
    for _ in range(rounds):
        picks = [rng.randrange(pairs) for _ in range(pairs)]
        sides = []
        for runs in (nvim_runs, rvi_runs):
            values = []
            for i in picks:
                values.extend(rng.choices(runs[i], k=len(runs[i])))
            sides.append(stat(values))
        diffs.append(sides[1] - sides[0])
    diffs.sort()
    lo = diffs[int((1 - level) / 2 * len(diffs))]
    hi = diffs[min(len(diffs) - 1, int((1 + level) / 2 * len(diffs)))]
    return lo, hi


def compare_diff(nvim_runs, rvi_runs, floor_abs=16 * 1024):
    """Compare signed per-run scalars (e.g. drift slopes in bytes/round) using a difference CI."""
    stat = statistic("p50")
    n, r = stat(pooled(nvim_runs)), stat(pooled(rvi_runs))
    diff = r - n
    ci = bootstrap_diff_ci(nvim_runs, rvi_runs, stat)
    if len(nvim_runs) <= 1:
        v = "n/a (1 pair)"
    elif abs(diff) > floor_abs and ci[0] > 0.0 and diff > 0.0:
        v = "rvi worse"
    elif abs(diff) > floor_abs and ci[1] < 0.0 and diff < 0.0:
        v = "rvi better"
    else:
        v = "within noise"
    return {"nvim": n, "rvi": r, "diff": diff, "diff_ci": list(ci), "verdict": v,
            "per_run": {"nvim": [stat(run) for run in nvim_runs], "rvi": [stat(run) for run in rvi_runs]}}
