#!/usr/bin/env python3
"""Self-test for the perf v3 suite (no editor, no msgpack needed).

Covers: proc_pid_rusage struct parsing against the current process, bootstrap CI
determinism and coverage, verdict rules (CI must exclude 1.0 AND the floor must
be exceeded), drift slope, and the summary/report shape on synthetic runs.
"""
import os
from pathlib import Path
import random
import resource
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests/benchmarks/flash-release"))
sys.path.insert(0, str(ROOT / "tests/benchmarks/perf-v3"))

import stats  # noqa: E402

MIB = 2 ** 20


def check_rusage():
    if sys.platform != "darwin":
        print("skip rusage: not macOS")
        return
    import rusage

    before = rusage.read(os.getpid())
    sum(i * i for i in range(1_000_000))
    after = rusage.read(os.getpid())
    usage = resource.getrusage(resource.RUSAGE_SELF)
    # user time converted from mach ticks must agree with getrusage (struct offsets + timebase)
    assert abs(after["user_ns"] / 1e9 - usage.ru_utime) < 0.05, (after["user_ns"], usage.ru_utime)
    assert abs(after["system_ns"] / 1e9 - usage.ru_stime) < 0.05, (after["system_ns"], usage.ru_stime)
    assert 1 * MIB < after["footprint"] < 4096 * MIB and after["resident"] > 1 * MIB
    assert after["lifetime_max_footprint"] >= after["footprint"]
    assert after["resident"] <= usage.ru_maxrss * 1.05  # macOS ru_maxrss is bytes
    d = rusage.delta(before, after)
    assert d["instructions"] > 10_000_000 and d["cycles"] > 0 and d["user_ns"] > 0, d
    sampler = rusage.Sampler(os.getpid(), 0, interval_s=0.01)
    sampler.start()
    while len(sampler.points) < 3:
        pass
    sampler.stop()
    assert sampler.peak(0, float("inf")) > 0


def check_bootstrap():
    rng = random.Random(1)
    nvim = [[rng.gauss(10, 1) for _ in range(100)] for _ in range(3)]
    same = [[rng.gauss(10, 1) for _ in range(100)] for _ in range(3)]
    slow = [[v * 1.3 for v in run] for run in nvim]
    p50 = stats.statistic("p50")
    a = stats.bootstrap_ratio_ci(nvim, slow, p50)
    assert a == stats.bootstrap_ratio_ci(nvim, slow, p50), "CI must be deterministic"
    assert 1.0 < a[0] <= 1.3 <= a[1] < 1.4, a
    b = stats.bootstrap_ratio_ci(nvim, same, p50)
    assert b[0] < 1.0 < b[1], b
    # one value per run (memory, startup): only pair resampling remains
    c = stats.bootstrap_ratio_ci([[10.0], [10.0]], [[12.0], [12.0]], p50)
    assert c == (1.2, 1.2), c
    assert stats.statistic("p99")(list(range(1, 201))) == 198


def check_verdicts():
    v = stats.verdict
    assert v(10.0, 12.0, (1.1, 1.3), "p95") == "rvi worse"
    assert v(10.0, 8.0, (0.7, 0.9), "p95") == "rvi better"
    assert v(10.0, 10.5, (1.01, 1.1), "p95") == "within noise"   # CI excludes 1 but < 1 ms floor
    assert v(10.0, 13.0, (0.98, 1.5), "p95") == "within noise"   # big, but CI includes 1
    assert v(1.0, 1.04, (1.01, 1.08), "p50") == "within noise"   # 0.04 ms < 0.05 ms floor
    assert v(1.0, 1.06, (1.01, 1.08), "p50") == "rvi worse"
    assert v(100 * MIB, 100.4 * MIB, (1.001, 1.01), "memory") == "within noise"
    assert v(100 * MIB, 101 * MIB, (1.001, 1.02), "memory") == "rvi worse"
    assert v(1e9, 1.015e9, (1.01, 1.02), "instructions") == "within noise"  # 1.5% < 2%
    assert v(1e9, 0.97e9, (0.96, 0.98), "instructions") == "rvi better"
    row = stats.compare_metric([[1.0, 2.0, 3.0]], [[2.0, 4.0, 6.0]], "p50", "bulk")
    assert row["nvim"] == 2.0 and row["rvi"] == 4.0 and row["diff_pct"] == 100.0
    assert row["per_run"] == {"nvim": [2.0], "rvi": [4.0]}
    assert row["verdict"] == "n/a (1 pair)"


def check_slope():
    assert stats.slope([5.0, 5.0, 5.0]) == 0.0
    assert abs(stats.slope([0.0, 2.0, 4.0, 6.0]) - 2.0) < 1e-12
    assert stats.slope([1.0]) == 0.0
    # Signed difference bootstrap CI (safe for zero and negative slopes)
    p50 = stats.statistic("p50")
    ci = stats.bootstrap_diff_ci([[-10.0], [-10.0]], [[20.0], [20.0]], p50)
    assert ci == (30.0, 30.0) and ci == stats.bootstrap_diff_ci([[-10.0], [-10.0]], [[20.0], [20.0]], p50)
    worse = stats.compare_diff([[10 * 1024], [12 * 1024], [11 * 1024]],
                               [[50 * 1024], [52 * 1024], [51 * 1024]])
    assert worse["verdict"] == "rvi worse" and worse["diff_ci"][0] > 0
    better = stats.compare_diff([[50 * 1024], [52 * 1024]], [[10 * 1024], [12 * 1024]])
    assert better["verdict"] == "rvi better" and better["diff_ci"][1] < 0
    small = stats.compare_diff([[0.0], [0.0]], [[5 * 1024], [5 * 1024]])
    assert small["verdict"] == "within noise"  # 5 KiB/round < 16 KiB/round floor
    one = stats.compare_diff([[0.0]], [[100 * 1024]])
    assert one["verdict"] == "n/a (1 pair)"


def check_long_session_config():
    import scenarios

    assert "long_session" in scenarios.SCENARIOS
    assert scenarios.SCENARIO_ROUNDS["long_session"] >= 30
    assert "long_session" not in scenarios.DEFAULT_SCENARIOS


def check_summary_shape():
    import perf_v3

    def run(editor, pair, scenario="insert_ts", scale=1.0, drift=0.2 * MIB, error=None):
        if error:
            return {"editor": editor, "pair": pair, "scenario": scenario, "error": error}
        return {"editor": editor, "pair": pair, "scenario": scenario,
                "startup": {"first_flush_ms": 40 * scale, "settled_ms": 50 * scale,
                            "footprint": 11 * MIB, "instructions": 5e8},
                "keys": {"insert_char": [1.0 * scale] * 20},
                "bulk": {}, "cost": {"instructions": [1e9 * scale] * 4, "cpu_ms": [60.0] * 4,
                                     "wall_ms": [70.0] * 4},
                "memory": {"settle": 11 * MIB, "peak": 20 * MIB, "after": 20 * MIB,
                           "drift_per_round": drift}}

    runs = [run("nvim", 1, "insert_ts", 1.0), run("rvi", 1, "insert_ts", 1.5),
            run("nvim", 2, "insert_ts", 1.0), run("rvi", 2, "insert_ts", 1.5),
            run("nvim", 3, "insert_ts", error="TimeoutError: x"),
            run("rvi", 3, "insert_ts", error="TimeoutError: x"),
            run("nvim", 1, "long_session", 1.0, drift=10 * 1024),
            run("rvi", 1, "long_session", 1.0, drift=50 * 1024),
            run("nvim", 2, "long_session", 1.0, drift=10 * 1024),
            run("rvi", 2, "long_session", 1.0, drift=50 * 1024)]
    summary = perf_v3.summarize(runs, ["insert_ts", "long_session"])
    rows = {(r["scenario"], r["metric"]): r for r in summary["rows"]}
    p50 = rows[("insert_ts", "insert_char p50")]
    assert p50["pairs"] == 2, "failed pair must be dropped for both editors"
    assert p50["verdict"] == "rvi worse" and abs(p50["diff_pct"] - 50.0) < 1e-9
    assert rows[("insert_ts", "footprint after")]["verdict"] == "within noise"
    assert rows[("insert_ts", "instructions / round")]["verdict"] == "rvi worse"
    assert "tail_flag" in rows[("insert_ts", "insert_char p99")]
    assert summary["drift_bytes_per_round"]["insert_ts"]["leak_flag"] == {"nvim": True, "rvi": True}
    ls_drift = summary["drift_bytes_per_round"]["long_session"]
    assert ls_drift["rounds"] >= 30 and ls_drift["verdict"] == "rvi worse"
    assert ls_drift["diff_ci"][0] > 0 and ls_drift["leak_flag"] == {"nvim": False, "rvi": True}
    report = {"provenance": {"nvim": {"path": "n", "version": "NVIM v0.12.6"},
                             "rvi": {"path": "r", "version": "NVIM rvi", "binary_rev": "abc"},
                             "config": {"path": "c", "rev": "d"}, "machine": "m", "date": "t"},
              "pairs": 3, "scenarios": ["insert_ts", "long_session"],
              "noise": {"ps": "%CPU COMM\n", "loadavg": [1, 2, 3]},
              "summary": summary, "runs": runs}
    md = perf_v3.markdown(report)
    for heading in ("## Memory", "## Latency", "## CPU cost", "## Memory drift", "## Failures"):
        assert heading in md, heading
    assert "CI (rvi-nvim)" in md and "| long_session | 30 |" in md
    assert "rvi pair 3 insert_ts: TimeoutError" in md


if __name__ == "__main__":
    check_rusage()
    check_bootstrap()
    check_verdicts()
    check_slope()
    check_long_session_config()
    check_summary_shape()
    print("perf_v3_verify: ok")
