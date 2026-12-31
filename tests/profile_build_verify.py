#!/usr/bin/env python3
"""Verify profiling build option (W3#33) preserves local symbols without altering defaults."""
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
MAKEFILE = ROOT / "Makefile"
RVI_BUILD_RS = ROOT / "crates/rvi/build.rs"
PROFILE_BIN = ROOT / "build/reovim-profile/bin/nvim"
DEFAULT_BIN = ROOT / "build/reovim/bin/nvim"


def verify_makefile_and_build_rs_contract() -> None:
    mk = MAKEFILE.read_text()
    assert "build-profile:" in mk and "rvi-bin-profile:" in mk, (
        "expected build-profile and rvi-bin-profile targets in Makefile"
    )
    assert "CARGO_PROFILE_RELEASE_STRIP=none" in mk
    assert "CARGO_PROFILE_RELEASE_DEBUG=line-tables-only" in mk
    assert "REOVIM_PROFILE_SYMBOLS=1" in mk

    brs = RVI_BUILD_RS.read_text()
    assert '"REOVIM_PROFILE_SYMBOLS"' in brs
    assert "cargo:rerun-if-env-changed={var}" in brs
    assert "cargo:rustc-link-arg=-Wl,-dead_strip" in brs
    assert "if !keep_local_symbols" in brs
    assert "cargo:rustc-link-arg=-Wl,-x" in brs


def verify_profile_binary_symbols_when_built() -> None:
    if sys.platform != "darwin" or not PROFILE_BIN.is_file():
        return
    dsym = Path(str(PROFILE_BIN) + ".dSYM")
    assert dsym.is_dir(), f"expected dSYM bundle at {dsym}"
    prof_local = subprocess.check_output(["nm", "-n", str(PROFILE_BIN)], text=True)
    # Local text symbols have lowercase 't' in nm output.
    prof_t_count = sum(1 for line in prof_local.splitlines() if " t " in line)
    assert prof_t_count > 1000, f"expected >1000 local text symbols in profile binary, got {prof_t_count}"
    if DEFAULT_BIN.is_file():
        def_local = subprocess.check_output(["nm", "-n", str(DEFAULT_BIN)], text=True)
        def_t_count = sum(1 for line in def_local.splitlines() if " t " in line)
        assert prof_t_count > def_t_count, (
            f"expected profile binary ({prof_t_count}) to keep more local symbols than default ({def_t_count})"
        )


def main() -> None:
    verify_makefile_and_build_rs_contract()
    verify_profile_binary_symbols_when_built()
    print("profile_build_verify: ok")


if __name__ == "__main__":
    main()
