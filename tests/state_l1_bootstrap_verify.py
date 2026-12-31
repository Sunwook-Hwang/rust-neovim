#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A5a: L1 reovim-state owns event/multiqueue.rs."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    state_toml = ROOT / "crates/state/Cargo.toml"
    dst = ROOT / "crates/state/src/event_multiqueue.rs"
    old = ROOT / "crates/core/src/event/multiqueue.rs"

    if not state_toml.is_file():
        fail("crates/state/Cargo.toml missing")
    if 'name = "reovim-state"' not in state_toml.read_text():
        fail("crates/state/Cargo.toml must declare reovim-state")
    if not dst.is_file():
        fail("crates/state/src/event_multiqueue.rs missing")
    if old.exists():
        fail("crates/core/src/event/multiqueue.rs should be moved to crates/state/src/event_multiqueue.rs")

    event_rs = (ROOT / "crates/core/src/event.rs").read_text()
    if (
        "pub use reovim_state::event_multiqueue as multiqueue;" not in event_rs
        and "pub use crate::event_multiqueue as multiqueue;" not in event_rs
    ):
        fail("crates/core/src/event.rs must re-export event_multiqueue as multiqueue")

    print("state_l1_bootstrap_verify: OK")


if __name__ == "__main__":
    main()
