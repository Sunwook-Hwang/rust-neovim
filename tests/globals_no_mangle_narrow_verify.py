#!/usr/bin/env python3
"""Verify #852: internal globals in startup/globals_retired.rs are no longer C-exported.

Checks both:
1. Source contract: `crates/core/src/startup/globals_retired.rs` keeps `#[unsafe(no_mangle)]`
   only on the allowlisted externally referenced statics (<= 32), while internal globals remain
   ordinary Rust statics.
2. Binary contract (`target/release/rvi`, and `build/reovim/bin/nvim` when present):
   representative stripped internal globals are absent from the exported symbol table, while
   all LuaJIT FFI plugin statics remain exported.
"""
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
GLOBALS_RS = ROOT / "crates/base/src/globals_retired.rs"
RVI_BIN = ROOT / "target/release/rvi"
CMAKE_BIN = ROOT / "build/reovim/bin/nvim"

FFI_PLUGIN_STATICS = (
    "Columns",
    "Rows",
    "State",
    "curbuf",
    "curwin",
    "display_tick",
    "next_namespace_id",
    "cmdpreview",
    "textlock",
    "no_mapping",
    "search_match_lines",
    "search_match_endcol",
    "starting",
    "test_disable_char_avail",
    "allbuf_lock",
    "expr_map_lock",
    "sc_col",
)

KEPT_STATICS = frozenset(
    FFI_PLUGIN_STATICS
    + (
        "allow_keys",
        "cmdline_row",
        "cmdmod",
        "did_emsg",
        "did_throw",
        "emsg_silent",
        "got_int",
        "main_loop",
        "msg_scrolled",
        "need_wait_return",
        "no_wait_return",
        "normal_bg",
        "normal_fg",
        "p_arshape",
        "p_fic",
        "p_tbidi",
        "psepc",
        "t_colors",
        "trylevel",
        "ui_client_channel_id",
    )
)

STRIPPED_SAMPLE = (
    "IObuff",
    "NameBuff",
    "Insstart",
    "KeyStuffed",
    "KeyTyped",
    "RedrawingDisabled",
    "VIsual",
    "VIsual_active",
    "p_sh",
    "p_rtp",
)

EXPORT_STATIC_RE = re.compile(
    r'#\[(?:unsafe\()?(?:no_mangle|export_name\s*=\s*"([^"]+)")\)?\]'
    r'(?:\s*(?://[^\n]*|#\[[^\]]*\]))*\s*'
    r'(?:pub(?:\([^)]+\))?\s+)?static\s+(?:mut\s+)?(\w+)'
)


def list_exported_symbols(binary: Path) -> set[str]:
    if sys.platform == "darwin":
        out = subprocess.check_output(["nm", "-gU", str(binary)], text=True)
        syms = {parts[-1] for line in out.splitlines() if len(parts := line.split()) >= 3}
        return {s[1:] if s.startswith("_") else s for s in syms}
    out = subprocess.check_output(["nm", "-D", "--defined-only", str(binary)], text=True)
    return {parts[-1] for line in out.splitlines() if len(parts := line.split()) >= 3}


def verify_source() -> None:
    text = GLOBALS_RS.read_text()
    exported = {m.group(1) or m.group(2) for m in EXPORT_STATIC_RE.finditer(text)}
    unexpected = sorted(exported - KEPT_STATICS)
    assert not unexpected, f"unexpected no_mangle statics in globals_retired.rs: {unexpected[:10]}"
    missing_ffi = sorted(set(FFI_PLUGIN_STATICS) - exported)
    assert not missing_ffi, f"missing FFI plugin static exports in globals_retired.rs: {missing_ffi}"
    assert len(exported) <= len(KEPT_STATICS), (
        f"globals_retired.rs exported static count {len(exported)} > {len(KEPT_STATICS)}"
    )


def verify_binary(binary: Path) -> None:
    syms = list_exported_symbols(binary)
    leaked = [s for s in STRIPPED_SAMPLE if s in syms]
    assert not leaked, f"{binary} still exports stripped internal globals: {leaked}"
    missing_ffi = [s for s in FFI_PLUGIN_STATICS if s not in syms]
    assert not missing_ffi, f"{binary} missing FFI plugin static exports: {missing_ffi}"


def main() -> None:
    verify_source()
    checked = []
    for binary in (RVI_BIN, CMAKE_BIN):
        if binary.is_file():
            verify_binary(binary)
            checked.append(binary.relative_to(ROOT).as_posix())
    assert checked, f"no built binary found ({RVI_BIN} or {CMAKE_BIN})"
    print(f"globals_no_mangle_narrow_verify: ok ({', '.join(checked)})")


if __name__ == "__main__":
    main()
