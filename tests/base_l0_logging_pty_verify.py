#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A2n: L0 logging/records, os_pty/fallback, os_win_pty/quote move into reovim-base."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    moved = [
        ("crates/core/src/logging/records.rs", "crates/base/src/logging_records.rs"),
        ("crates/core/src/os_pty/fallback.rs", "crates/base/src/os_pty_fallback.rs"),
        ("crates/core/src/os_win_pty/quote.rs", "crates/base/src/os_win_pty_quote.rs"),
    ]
    for old_rel, new_rel in moved:
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} should be moved to {new_rel}")

    # The log is found and opened above L0, which is not called back for it.
    upcalls = (ROOT / "crates/base/src/upcalls.rs").read_text()
    for sym in ("reovim_upcall_l0_log_path_init", "reovim_upcall_l0_os_exepath"):
        if sym in upcalls:
            fail(f"crates/base/src/upcalls.rs still declares {sym}")

    print("base_l0_logging_pty_verify: OK")


if __name__ == "__main__":
    main()
