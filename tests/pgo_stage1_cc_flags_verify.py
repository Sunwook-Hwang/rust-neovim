#!/usr/bin/env python3
"""PGO stage 1 must instrument Rust code only, and must keep mimalloc.

cc-rs (1.2.x) copies `-Cprofile-generate` from `CARGO_ENCODED_RUSTFLAGS` into
`-fprofile-generate` for C built by build scripts (mimalloc, ...). The system
clang writes its `__llvm_prf_data` records in its own LLVM layout, while the
profile runtime comes from rustc's LLVM. At exit the runtime misreads those
records and the instrumented binary is killed by SIGSEGV (even `--version`).

Stage 1 therefore appends `-fno-profile-generate` to `CFLAGS_<host>` (cc-rs
reads that variable last). Stage 1 and stage 3 then build the same Rust code
with the same allocator, so `-Cprofile-use` finds matching function hashes.
"""
from __future__ import annotations

import importlib.util
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("build_pgo", ROOT / "scripts" / "build_pgo.py")
assert SPEC is not None and SPEC.loader is not None
build_pgo = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(build_pgo)

HOST = "aarch64-apple-darwin"
KEY = "CFLAGS_aarch64_apple_darwin"

env = build_pgo.stage1_cc_env({}, HOST)
assert env == {KEY: "-fno-profile-generate"}, env

env = build_pgo.stage1_cc_env({KEY: "-O2 -g"}, HOST)
assert env[KEY].split() == ["-O2", "-g", "-fno-profile-generate"], env

host_line = build_pgo.rustc_host("rustc 1.0\nhost: x86_64-unknown-linux-gnu\nrelease: 1.0\n")
assert host_line == "x86_64-unknown-linux-gnu", host_line

lib = (ROOT / "crates/core/src/lib.rs").read_text(encoding="utf-8")
m = re.search(r"(#\[cfg\([^\]]*\)\]\s*)?#\[global_allocator\]\s*static \w+: mimalloc::MiMalloc", lib)
assert m and not m.group(1), f"mimalloc must be the unconditional global allocator: {m and m.group(0)}"

for rel in ("crates/core/src/lib.rs", "crates/base/src/allocation.rs", "crates/core/Cargo.toml", "scripts/build_pgo.py"):
    text = (ROOT / rel).read_text(encoding="utf-8")
    assert "rvi_pgo_instrument" not in text, f"{rel} still builds a different stage 1 (rvi_pgo_instrument)"

print("pgo_stage1_cc_flags_verify: ok")
