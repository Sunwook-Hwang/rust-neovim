#!/usr/bin/env python3
"""Verify L0 reovim-base C4 R1a cycle breaks: zero upward crate:: refs in decoupled L0 modules."""
# mode: static boundary audit for L0 crate-split cycle break, no editor launch

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CORE_SRC = ROOT / "crates" / "core" / "src"

RE_LINE_COMMENT = re.compile(r"//.*$", re.MULTILINE)
RE_CRATE_PATH = re.compile(r"\bcrate::([a-zA-Z_][a-zA-Z0-9_]*)")

# Allowed L0-internal crate:: targets for these decoupled L0 modules
L0_ALLOWED = {
    "allocation",
    "codec",
    "cstr_arg",  # a module of reovim-base that refers to nothing above it
    "ffi",
    "foundations",
    "garray",
    "grapheme",
    "hashtab",
    "key_trace",
    "keycodes",
    "libc_ext",  # checked below: it refers to nothing above it
    "live_state",  # moved into reovim-base after this check was written
    "mpack",
    "render",
    "text",
    "text_unicode",
    "unicode",
    "utf8",
    "utf8proc",
}

TARGETS = [
    ROOT / "crates" / "base" / "src" / "libc_ext.rs",
    ROOT / "crates" / "base" / "src" / "mpack.rs",
    ROOT / "crates" / "base" / "src" / "grapheme.rs",
    ROOT / "crates" / "base" / "src" / "unicode.rs",
    ROOT / "crates" / "base" / "src" / "render.rs",
    ROOT / "crates" / "base" / "src" / "text_unicode.rs",
    ROOT / "crates" / "base" / "src" / "utf8proc.rs",
    ROOT / "crates" / "base" / "src" / "utf8proc" / "grapheme_break.rs",
]


def main() -> None:
    errors: list[str] = []

    # 1. All decoupled L0 files + crates/base/src/uv_native/*.rs must have 0 upward crate:: refs
    uv_native_dir = ROOT / "crates" / "base" / "src" / "uv_native"
    all_files = list(TARGETS) + sorted(uv_native_dir.rglob("*.rs"))
    for fp in all_files:
        if not fp.is_file():
            errors.append(f"Missing target file: {fp.relative_to(ROOT)}")
            continue
        clean = RE_LINE_COMMENT.sub("", fp.read_text())
        for m in RE_CRATE_PATH.finditer(clean):
            top = m.group(1)
            if top not in L0_ALLOWED:
                errors.append(
                    f"Upward crate::{top} ref in {fp.relative_to(ROOT)}"
                )

    # 3. grapheme.rs must not call os_shell::message_host
    g_text = (ROOT / "crates" / "base" / "src" / "grapheme.rs").read_text()
    if "os_shell" in g_text:
        errors.append("crates/base/src/grapheme.rs still references os_shell")

    # 4. crates/base/src/libc_ext.rs must define Iovec directly (no crate::filesystem ref)
    libc_text = (ROOT / "crates" / "base" / "src" / "libc_ext.rs").read_text()
    if "crate::filesystem" in libc_text:
        errors.append("crates/base/src/libc_ext.rs still references crate::filesystem")

    assert not errors, "L0 C4 cycle-break violations:\n  " + "\n  ".join(errors)
    print(f"base_l0_cycle_break_verify: OK ({len(all_files)} L0 files verified, 0 upward refs)")


if __name__ == "__main__":
    main()
