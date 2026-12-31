#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A2f: `allocation` + `foundations/memory_retired` live in L0 `reovim-base`.

The allocation kernels and the retired `memory.c` table are the hub that most remaining
L0 modules (codec, hashtab, garray, text, filesystem, ...) need before they can move.
Their four upward calls (scrollback release, memfile release, preserve_exit, the E342
report) are cold out-of-memory paths and go through `crates/base/src/upcalls.rs` (R1b).
"""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent.parent
BASE = ROOT / "crates/base/src"
CORE = ROOT / "crates/core/src"
# Existing C exports only: no new `#[no_mangle]` (boundary ceiling, zero `nm -gU` diff).
UPCALLS = ("clear_sb_text", "mf_release_all", "emsg", "preserve_exit")


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    for rel in ("allocation.rs", "memory_retired.rs", "upcalls.rs"):
        if not (BASE / rel).is_file():
            fail(f"crates/base/src/{rel} missing")
    for rel in ("allocation.rs", "foundations/memory_retired.rs"):
        if (CORE / rel).exists():
            fail(f"crates/core/src/{rel} should have moved to crates/base/src")

    # No upward path may remain in the moved files: only L0 modules or the upcalls file.
    l0_roots = {"ffi", "foundations", "startup", "upcalls", "allocation", "heap_text", "c_memory", "api_arena", "memory_retired", "editor_globals", "errors", "cstr_arg"}
    for rel in ("allocation.rs", "memory_retired.rs"):
        text = (BASE / rel).read_text()
        for m in re.finditer(r"\bcrate::([a-z_]+)(?:::([a-z_]+))?", text):
            root, sub = m.group(1), m.group(2)
            if root not in l0_roots:
                fail(f"crates/base/src/{rel} references upward module crate::{root}")
            if root == "startup" and sub not in (None, "globals_retired"):
                fail(f"crates/base/src/{rel} references crate::startup::{sub} (only globals_retired is L0)")
            if root == "foundations" and sub not in (None, "memory_retired", "layout"):
                fail(f"crates/base/src/{rel} references crate::foundations::{sub}")

    upcalls = (BASE / "upcalls.rs").read_text()
    if len(re.findall(r'extern\s+"C(?:-unwind)?"\s*\{', upcalls)) != 1:
        fail("crates/base/src/upcalls.rs must hold exactly one extern block")
    checks = (CORE / "upcall_checks.rs").read_text()
    for sym in UPCALLS:
        if f"fn {sym}(" not in upcalls:
            fail(f"crates/base/src/upcalls.rs missing {sym}")
        if not re.search(rf"reovim_base::upcalls::{sym}\b", checks):
            fail(f"crates/core/src/upcall_checks.rs missing signature check for {sym}")

    lib = (CORE / "state.rs" if (CORE / "state.rs").exists() else CORE / "lib.rs").read_text()
    if "pub use reovim_base::allocation;" not in lib:
        fail("crates/core/src/lib.rs must re-export allocation from reovim_base")
    if "reovim_base::memory_retired" not in (CORE / "foundations.rs").read_text():
        fail("crates/core/src/foundations.rs must re-export memory_retired from reovim_base")

    state_toml = ROOT / "crates/state/Cargo.toml"
    core_toml = (state_toml if state_toml.exists() else ROOT / "crates/core/Cargo.toml").read_text()
    if '"reovim-base/alloc-hooks"' not in core_toml:
        fail("crates/core/Cargo.toml alloc-hooks must forward to reovim-base/alloc-hooks")

    print("base_l0_allocation_verify: OK")


if __name__ == "__main__":
    main()
