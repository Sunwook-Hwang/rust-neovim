#!/usr/bin/env python3
"""Verify T1 `[profile.verify]` contract: fast verification profile without touching release/size/PGO."""
from __future__ import annotations

from pathlib import Path
import re
import tomllib

ROOT = Path(__file__).resolve().parents[1]
CARGO_TOML = ROOT / "Cargo.toml"
MAKEFILE = ROOT / "Makefile"


def verify_cargo_profile() -> None:
    data = tomllib.loads(CARGO_TOML.read_text())
    profiles = data.get("profile", {})

    rel = profiles.get("release", {})
    assert rel.get("lto") == "fat", f"release lto must stay fat, got: {rel!r}"
    assert rel.get("codegen-units") == 1, f"release codegen-units must stay 1, got: {rel!r}"

    ver = profiles.get("verify")
    assert isinstance(ver, dict), "Cargo.toml must define [profile.verify]"
    assert ver.get("inherits") == "release", f"verify must inherit release, got: {ver!r}"
    assert ver.get("lto") == "thin", f"verify lto must be thin, got: {ver!r}"
    assert ver.get("codegen-units") == 16, f"verify codegen-units must be 16, got: {ver!r}"
    assert ver.get("incremental") is True, f"verify incremental must be true, got: {ver!r}"


def _target_body(mk: str, name: str) -> str:
    # Skip target-specific variable lines such as `test: export PATH := ...`.
    m = re.search(
        rf"^{re.escape(name)}:(?!\s*(?:export|override)\b)(?![^\n#]*=)[^\n]*\n((?:(?:\t| ).*\n|\n)*)",
        mk,
        re.MULTILINE,
    )
    assert m, f"Makefile target {name!r} not found"
    return m.group(1)


def verify_makefile() -> None:
    mk = MAKEFILE.read_text()
    assert "build-verify" in mk and "rvi-bin-verify" in mk, (
        "Makefile must define build-verify and rvi-bin-verify targets"
    )

    build_verify = _target_body(mk, "build-verify")
    assert "--profile verify" in build_verify, (
        "build-verify must build with --profile verify"
    )
    assert "build/reovim-verify" in build_verify, (
        "build-verify must use isolated build/reovim-verify directory"
    )

    rvi_verify = _target_body(mk, "rvi-bin-verify")
    assert "--profile verify" in rvi_verify, "rvi-bin-verify must build with --profile verify"

    # Release, size check, and PGO targets must stay strictly on release profile.
    build_rel = _target_body(mk, "build")
    assert "--profile verify" not in build_rel, "build target must remain release"
    assert "build/reovim" in build_rel, "build target must still output to build/reovim"

    rvi_rel = _target_body(mk, "rvi-bin")
    assert "--release" in rvi_rel and "--profile verify" not in rvi_rel, (
        "rvi-bin must remain --release for binary_size_check.py"
    )

    test_body = _target_body(mk, "test")
    assert "python3 tests/binary_size_check.py" in test_body
    assert "python3 tests/verify_profile_contract.py" in test_body

    pgo_body = _target_body(mk, "build-pgo")
    assert "verify" not in pgo_body, "build-pgo must remain release"


def main() -> None:
    verify_cargo_profile()
    verify_makefile()
    print("verify_profile_contract: ok")


if __name__ == "__main__":
    main()
