#!/usr/bin/env python3
"""Self-test for the FLASH benchmark harness v2 (no editor, no msgpack needed).

Covers the statistics and bookkeeping the reports rely on:
nearest-rank percentiles, spike-burst grouping, the >20% & >1 ms tail rule,
pair-order alternation, launcher resolution, and that the v2 suite keeps
workload time separate from harness sleeps.
"""
import os
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests/benchmarks/flash-release"))

import harness  # noqa: E402
import memory_latency  # noqa: E402
import memory_stability  # noqa: E402


def check_percentile():
    values = list(range(1, 201))  # 1..200
    assert harness.percentile(values, 50) == 100
    assert harness.percentile(values, 99) == 198  # third largest of 200: why p99 is noisy
    assert harness.percentile(values, 100) == 200
    assert harness.percentile([5.0], 99) == 5.0
    s = harness.summarize_samples([1.0, 2.0, 3.0, 4.0])
    assert s == {"p50_ms": 2.0, "p95_ms": 4.0, "p99_ms": 4.0, "p100_ms": 4.0, "n": 4}, s


def check_bursts():
    flat = [1.0] * 100
    assert harness.spike_bursts(flat) == []
    spiky = [1.0] * 100
    for i in (10, 12, 14, 60):  # gaps <= 2 samples join one burst
        spiky[i] = 10.0
    assert harness.spike_bursts(spiky) == [{"first": 10, "last": 14, "count": 3},
                                           {"first": 60, "last": 60, "count": 1}]


def check_tail_rule():
    # +318% but only +0.2 ms: not a regression under the >20% & >1 ms rule
    assert not harness.tail_regression([0.1, 0.1], [0.42, 0.42])["regression"]
    # +1.5 ms but only +10%: not a regression
    assert not harness.tail_regression([15.0], [16.5])["regression"]
    # +1.2 ms and +24%: regression
    assert harness.tail_regression([5.0], [6.2])["regression"]
    c = harness.compare([10.0, 12.0, 14.0], [9.0, 9.0, 9.0])
    assert c["nvim"] == 12.0 and c["rvi"] == 9.0 and abs(c["diff_pct"] + 25.0) < 1e-9, c


def check_pairs_and_launcher():
    assert harness.paired_order(0) == ["nvim", "rvi"]
    assert harness.paired_order(1) == ["rvi", "nvim"]
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        binary = tmp / "build/stable/bin/nvim"
        binary.parent.mkdir(parents=True)
        binary.write_bytes(b"\xcf\xfa\xed\xfe")  # Mach-O magic, not a script
        launcher = tmp / "rvim"
        assert (ROOT / "rvim").is_symlink(), "expected repo root rvim to be a symlink"
        launcher.symlink_to(os.readlink(ROOT / "rvim"))
        assert harness.resolve_binary(launcher) == binary.resolve()
        assert harness.resolve_binary(binary) == binary.resolve()
        (tmp / "build/stable/REVISION").write_text("9449d6b6\n")
        assert harness.binary_revision(launcher) == "9449d6b6"
        wrapper = tmp / "run-rvi.sh"
        wrapper.write_text(f'#!/bin/sh\nexport VIMRUNTIME=/x\nexec "{binary}" "$@"\n')
        assert harness.resolve_binary(wrapper) == binary.resolve()
        opaque = tmp / "opaque.sh"
        opaque.write_text('#!/bin/sh\nexec "$NVIM_BIN" "$@"\n')
        assert harness.resolve_binary(opaque) == opaque.resolve()
        assert harness.text_segment_bytes(opaque) is None  # must not raise


def check_suite_shape():
    # Workload time is measured in the editor, never around harness sleeps.
    assert "vim.uv.hrtime()" in memory_stability.timed("ExpX.run()")
    names = set(memory_stability.EXPERIMENTS)
    assert "exp_c2_substitute_undo_40" in names and "exp_c_regex_search_400" not in names, names
    with tempfile.TemporaryDirectory() as tmp:
        memory_stability.write_fixtures(Path(tmp))
        medium = (Path(tmp) / "medium20k.lua").read_text().splitlines()
        assert len(medium) == 20000 and medium[0] == 'local value_0 = "한글🙂 0 payload_text"'
        assert len(list(Path(tmp).glob("buf_*.lua"))) == 150
    # v2 summary computes pooled + per-run tails from per-run samples.
    run = lambda editor, base: {  # noqa: E731
        "editor": editor, "startup_rss_bytes": 1, "idle_rss_bytes": 1, "peak_rss_bytes_macos": 1,
        "latency": {"normal_before": {op: {"samples_ms": [base] * 9 + [base * 4], "p50_ms": base,
                                           "p99_ms": base * 4, "bursts": []}
                                      for op in ("cursor", "replace")}}}
    summary = memory_latency.summarize([run("nvim", 1.0), run("rvi", 1.0)])
    row = summary["latency"]["normal_before/cursor"]
    assert row["nvim"]["pooled"]["p99_ms"] == 4.0 and not row["p99_rule"]["regression"], row


def main():
    for check in (check_percentile, check_bursts, check_tail_rule, check_pairs_and_launcher,
                  check_suite_shape):
        check()
        print(f"ok {check.__name__}")
    print("flash harness v2 self-test passed")


if __name__ == "__main__":
    main()
