#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A2e: L0 hash/sha256/layout move."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    base_hash = ROOT / "crates/base/src/hash.rs"
    if not base_hash.is_file():
        fail("crates/base/src/hash.rs missing")
    hash_src = base_hash.read_text()
    if "pub fn hash_bytes(" not in hash_src and "pub const fn hash_bytes(" not in hash_src:
        fail("crates/base/src/hash.rs missing hash_bytes")
    if "unsafe" in hash_src:
        fail("crates/base/src/hash.rs hashes slices, not pointers")

    core_lib = ((ROOT / "crates/core/src/state.rs" if (ROOT / "crates/core/src/state.rs").exists() else ROOT / "crates/core/src/lib.rs")).read_text()
    if "fn hash_bytes(" in core_lib:
        fail("crates/core/src/lib.rs must not duplicate hash_bytes")

    base_sha256 = ROOT / "crates/base/src/sha256.rs"
    old_sha256 = ROOT / "crates/core/src/codec/sha256.rs"
    if not base_sha256.is_file():
        fail("crates/base/src/sha256.rs missing")
    if old_sha256.exists():
        fail("crates/core/src/codec/sha256.rs should be moved to crates/base/src/sha256.rs")
    core_codec = ROOT / "crates/core/src/codec.rs"
    codec_rs = (core_codec if core_codec.is_file() else ROOT / "crates/base/src/codec.rs").read_text()
    if "pub use reovim_base::sha256;" not in codec_rs and "pub use crate::sha256;" not in codec_rs:
        fail("codec.rs must re-export sha256 from reovim-base")

    base_layout = ROOT / "crates/base/src/layout.rs"
    if not base_layout.is_file() or "macro_rules! layout" not in base_layout.read_text():
        fail("crates/base/src/layout.rs must define macro_rules! layout")
    foundations_rs = (ROOT / "crates/core/src/foundations.rs").read_text()
    if "reovim_base::layout" not in foundations_rs:
        fail("crates/core/src/foundations.rs must re-export layout from reovim_base")

    alloc_dir = ROOT / "crates/core/src/allocation"
    if alloc_dir.is_dir():
        for p in sorted(alloc_dir.rglob("*.rs")):
            if "crate::value::" in p.read_text():
                fail(f"{p.relative_to(ROOT)} still references crate::value::")

    resolver_rs = (ROOT / "crates/core/build_codegen/symbol_resolver.rs").read_text()
    if "base_globals.is_file()" in resolver_rs and "assert!" not in resolver_rs and "panic!" not in resolver_rs:
        fail("symbol_resolver.rs must fail loudly if crates/base/src/globals_retired.rs is missing")

    print("base_l0_hash_sha256_verify: OK")


if __name__ == "__main__":
    main()
