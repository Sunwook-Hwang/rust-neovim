#!/usr/bin/env python3
"""Unit tests for pure logic in scripts/build_pgo.py."""

from __future__ import annotations

import importlib.util
import os
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("build_pgo", ROOT / "scripts" / "build_pgo.py")
assert SPEC is not None and SPEC.loader is not None
build_pgo = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(build_pgo)


def test_llvm_version_parsing_and_matching() -> None:
    rustc_v23 = (
        "rustc 1.100.0 (0ef1bc386 2026-11-09)\n"
        "host: aarch64-apple-darwin\n"
        "LLVM version: 23.1.6\n"
    )
    prof_v23 = "Homebrew LLVM version 23.1.6\n  Optimized build.\n"
    prof_v21 = "Apple LLVM version 21.0.0\n  Optimized build.\n"

    major, full = build_pgo.parse_llvm_major(rustc_v23)
    assert major == 23 and full == "23.1.6", (major, full)

    m, rf, pf = build_pgo.check_llvm_version_match(rustc_v23, prof_v23)
    assert (m, rf, pf) == (23, "23.1.6", "23.1.6"), (m, rf, pf)

    try:
        build_pgo.check_llvm_version_match(rustc_v23, prof_v21)
    except RuntimeError as err:
        assert "mismatch" in str(err).lower() and "23.1.6" in str(err) and "21.0.0" in str(err)
    else:
        raise AssertionError("Expected RuntimeError on LLVM major version mismatch")


def test_profdata_parsing_and_order_generation() -> None:
    sample_show = """Counters:
  _RNvNtCsHash_11reovim_core4cold:
    Hash: 0x0a4d0ad3efffffff
    Counters: 1
    Block counts: [0]
  reovim_core.abc-cgu.0;_RNvNtCsHash_11reovim_core4maps11find_bucket:
    Hash: 0x05fcfa1ab42b0f02
    Counters: 3
    Block counts: [10, 500, 0]
  main_entry:
    Hash: 0x051e29ee1fd0b3cf
    Counters: 2
    Block counts: [120, 40]
  dup.c:_RNvNtCsHash_11reovim_core4maps11find_bucket:
    Hash: 0x05fcfa1ab42b0f02
    Counters: 1
    Block counts: [5]
"""
    total, executed = build_pgo.parse_profdata_counts(sample_show)
    assert total == 4, total
    assert len(executed) == 3, executed

    darwin_order = build_pgo.generate_order_file_lines(executed, darwin=True)
    assert darwin_order == [
        "__RNvNtCsHash_11reovim_core4maps11find_bucket",
        "_main_entry",
    ], darwin_order

    linux_order = build_pgo.generate_order_file_lines(executed, darwin=False)
    assert linux_order == [
        "_RNvNtCsHash_11reovim_core4maps11find_bucket",
        "main_entry",
    ], linux_order


def test_order_match_rate_and_threshold_warning() -> None:
    order = ["_a", "_b", "_c", "_d", "_e"]
    matched, total, rate, below = build_pgo.compute_order_match_rate(
        order, {"_a", "_b", "_c", "_d", "_other"}, warn_threshold=0.80
    )
    assert (matched, total, below) == (4, 5, False), (matched, total, rate, below)
    assert abs(rate - 0.80) < 1e-9

    matched2, total2, rate2, below2 = build_pgo.compute_order_match_rate(
        order, {"_a", "_b", "_c"}, warn_threshold=0.80
    )
    assert (matched2, total2, below2) == (3, 5, True), (matched2, total2, rate2, below2)
    assert abs(rate2 - 0.60) < 1e-9

    m0, t0, r0, b0 = build_pgo.compute_order_match_rate([], {"_a"}, warn_threshold=0.80)
    assert (m0, t0, r0, b0) == (0, 0, 0.0, True)


def test_isolated_build_dir_guard() -> None:
    assert build_pgo.DEFAULT_BUILD_DIR.resolve() == (ROOT / "build" / "reovim-pgo").resolve()
    assert build_pgo.DEFAULT_BUILD_DIR.resolve() != (ROOT / "build" / "reovim").resolve()

    ok = build_pgo.validate_isolated_build_dir(ROOT / "build" / "reovim-pgo", ROOT)
    assert ok == (ROOT / "build" / "reovim-pgo").resolve()

    for forbidden in (ROOT / "build" / "reovim", ROOT / "build" / "reovim" / "nested"):
        try:
            build_pgo.validate_isolated_build_dir(forbidden, ROOT)
        except ValueError as err:
            assert "standard build directory" in str(err)
        else:
            raise AssertionError(f"Expected ValueError for standard build dir: {forbidden}")


def test_ld64_link_map_parsing() -> None:
    sample_map = """# Path: build/reovim-pgo/bin/nvim
# Arch: arm64
# Object files:
[  0] linker synthesized
[ 29] libreovim_core.a(cgu.0.rcgu.o)
# Sections:
# Address\tSize    \tSegment\tSection
0x100002000\t0x001000\t__TEXT\t__text
# Symbols:
# Address\tSize    \tFile  Name
0x100002000\t0x000040\t[ 29] __RNvNtCsHash_11reovim_core4maps11find_bucket
0x100002040\t0x000020\t[ 29] _main_entry
# Dead Stripped Symbols:
# Size    \tFile  Name
<<dead>> \t0x000020\t[ 29] _dead_sym
"""
    syms = build_pgo.parse_ld64_link_map_symbols(sample_map)
    assert syms == {"__RNvNtCsHash_11reovim_core4maps11find_bucket", "_main_entry"}, syms
    assert "_dead_sym" not in syms


def test_training_workload_includes_tui_scroll_and_terminal() -> None:
    assert r"\<C-e>" in build_pgo.PTY_TRAIN_DRIVER and "redraw" in build_pgo.PTY_TRAIN_DRIVER
    assert "nvim_open_term" in build_pgo.HEADLESS_TRAIN_LUA
    assert "nvim_chan_send" in build_pgo.HEADLESS_TRAIN_LUA
    assert build_pgo.DEFAULT_PTY_TIMEOUT_SECS >= 60.0, build_pgo.DEFAULT_PTY_TIMEOUT_SECS


def test_llvm_profdata_env_override_is_authoritative() -> None:
    rustc_v23 = "rustc 1.100.0\nhost: aarch64-apple-darwin\nLLVM version: 23.1.6\n"
    prev = os.environ.get("LLVM_PROFDATA")
    try:
        with tempfile.TemporaryDirectory(prefix="rvi-profdata-test-") as td:
            tmp = Path(td)

            # 1. Nonexistent LLVM_PROFDATA must fail immediately without fallback.
            os.environ["LLVM_PROFDATA"] = str(tmp / "does-not-exist")
            try:
                build_pgo.find_llvm_profdata(rustc_v23)
            except RuntimeError as err:
                assert "does not exist" in str(err), str(err)
            else:
                raise AssertionError("Expected RuntimeError for missing LLVM_PROFDATA")

            # 2. Mismatched LLVM_PROFDATA must fail immediately without fallback.
            bad = tmp / "llvm-profdata-21"
            bad.write_text("#!/bin/sh\necho 'Homebrew LLVM version 21.0.0'\n")
            bad.chmod(0o755)
            os.environ["LLVM_PROFDATA"] = str(bad)
            try:
                build_pgo.find_llvm_profdata(rustc_v23)
            except RuntimeError as err:
                assert "mismatch" in str(err).lower(), str(err)
            else:
                raise AssertionError("Expected RuntimeError for mismatched LLVM_PROFDATA")

            # 3. Matching LLVM_PROFDATA returns that exact binary.
            good = tmp / "llvm-profdata-23"
            good.write_text("#!/bin/sh\necho 'Homebrew LLVM version 23.1.6'\n")
            good.chmod(0o755)
            os.environ["LLVM_PROFDATA"] = str(good)
            found, ver = build_pgo.find_llvm_profdata(rustc_v23)
            assert found == good and ver == "23.1.6", (found, ver)
    finally:
        if prev is None:
            os.environ.pop("LLVM_PROFDATA", None)
        else:
            os.environ["LLVM_PROFDATA"] = prev


def test_compose_linker_and_cargo_args_for_linux_pgo_runpath() -> None:
    lin_flags = build_pgo.compose_linker_flags("linux", extra_linker_flags="-Wl,--enable-new-dtags")
    assert lin_flags == "-Wl,--gc-sections -Wl,--enable-new-dtags", lin_flags

    cargo_link = build_pgo.compose_cargo_link_args(
        "linux",
        extra_linker_flags="-Wl,--enable-new-dtags -Wl,-rpath,$ORIGIN/../lib",
    )
    assert cargo_link == [
        "-Clink-arg=-Wl,--enable-new-dtags",
        "-Clink-arg=-Wl,-rpath,$ORIGIN/../lib",
    ], cargo_link

    mac_link = build_pgo.compose_cargo_link_args(
        "darwin",
        order_file=Path("/tmp/order.txt"),
        link_map=Path("/tmp/link.map"),
    )
    assert mac_link == [
        "-Clink-arg=-Wl,-order_file,/tmp/order.txt",
        "-Clink-arg=-Wl,-map,/tmp/link.map",
    ], mac_link


def test_pty_timeout_resolution_and_empty_env() -> None:
    import subprocess

    assert build_pgo.resolve_pty_timeout(None, None) == build_pgo.DEFAULT_PTY_TIMEOUT_SECS
    assert build_pgo.resolve_pty_timeout(None, "") == build_pgo.DEFAULT_PTY_TIMEOUT_SECS
    assert build_pgo.resolve_pty_timeout(None, "   ") == build_pgo.DEFAULT_PTY_TIMEOUT_SECS
    assert build_pgo.resolve_pty_timeout(None, "45.5") == 45.5
    assert build_pgo.resolve_pty_timeout(120.0, "") == 120.0
    assert build_pgo.resolve_pty_timeout(120.0, "not-a-float") == 120.0

    for cli_val, env_val in ((0.0, None), (-5.0, None), (None, "0"), (None, "abc")):
        try:
            build_pgo.resolve_pty_timeout(cli_val, env_val)
        except ValueError:
            pass
        else:
            raise AssertionError(f"Expected ValueError for {(cli_val, env_val)!r}")

    proc = subprocess.run(
        [sys.executable, str(ROOT / "scripts" / "build_pgo.py"), "--help"],
        env=os.environ | {"REOVIM_PGO_PTY_TIMEOUT": ""},
        capture_output=True,
        text=True,
    )
    assert proc.returncode == 0 and "--pty-timeout" in proc.stdout, proc.stderr


def test_stage1_cargo_args_carry_no_steel_feature() -> None:
    args = build_pgo.compose_rvi_cargo_args()
    assert args == ["cargo", "build", "--offline", "--locked", "--release", "-p", "rvi"], args
    assert not any("steel" in arg for arg in args), args


def test_order_match_rate_gate_fails_on_disambiguator_mismatch() -> None:
    # Regression: Stage 1 and Stage 3 built with different feature sets (Cs71K... vs Cs5xq...)
    # dropped match rate to ~11.1% (only unmangled C symbols matched).
    order_syms = [
        "_main",
        "__RNvNtCs71K00000000_11reovim_core4maps11find_bucket",
        "__RNvNtCs71K00000000_11reovim_core6render8win_line",
        "__RNvNtCs71K00000000_11reovim_core5regex7regexec",
        "__RNvNtCs71K00000000_11reovim_core6buffer8ml_get",
        "__RNvNtCs71K00000000_11reovim_core4eval6eval0",
        "__RNvNtCs71K00000000_11reovim_core5ui_rs5flush",
        "__RNvNtCs71K00000000_11reovim_core5event4loop",
        "__RNvNtCs71K00000000_11reovim_core5mpack6decode",
    ]
    mismatched_bin = {
        "_main",
        "__RNvNtCs5xq99999999_11reovim_core4maps11find_bucket",
        "__RNvNtCs5xq99999999_11reovim_core6render8win_line",
        "__RNvNtCs5xq99999999_11reovim_core5regex7regexec",
        "__RNvNtCs5xq99999999_11reovim_core6buffer8ml_get",
        "__RNvNtCs5xq99999999_11reovim_core4eval6eval0",
        "__RNvNtCs5xq99999999_11reovim_core5ui_rs5flush",
        "__RNvNtCs5xq99999999_11reovim_core5event4loop",
        "__RNvNtCs5xq99999999_11reovim_core5mpack6decode",
    }
    matched, total, rate, below = build_pgo.compute_order_match_rate(order_syms, mismatched_bin)
    assert (matched, total, below) == (1, 9, True) and abs(rate - 1 / 9) < 1e-9

    try:
        build_pgo.verify_order_match_rate(order_syms, mismatched_bin)
    except RuntimeError as err:
        assert "11.1%" in str(err) and "60%" in str(err), str(err)
    else:
        raise AssertionError("Expected RuntimeError when order_file match rate < 80%")

    # Explicit opt-out returns without raising.
    m_low, t_low, _r_low, b_low = build_pgo.verify_order_match_rate(
        order_syms, mismatched_bin, allow_low_match=True
    )
    assert (m_low, t_low, b_low) == (1, 9, True)

    # Matching disambiguators pass the gate.
    matched_bin = set(order_syms)
    m_ok, t_ok, r_ok, b_ok = build_pgo.verify_order_match_rate(order_syms, matched_bin)
    assert (m_ok, t_ok, b_ok) == (9, 9, False) and abs(r_ok - 1.0) < 1e-9


def main() -> int:
    test_llvm_version_parsing_and_matching()
    test_profdata_parsing_and_order_generation()
    test_order_match_rate_and_threshold_warning()
    test_isolated_build_dir_guard()
    test_ld64_link_map_parsing()
    test_training_workload_includes_tui_scroll_and_terminal()
    test_llvm_profdata_env_override_is_authoritative()
    test_compose_linker_and_cargo_args_for_linux_pgo_runpath()
    test_pty_timeout_resolution_and_empty_env()
    test_stage1_cargo_args_carry_no_steel_feature()
    test_order_match_rate_gate_fails_on_disambiguator_mismatch()
    print("build_pgo_verify: OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
