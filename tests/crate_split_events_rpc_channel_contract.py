#!/usr/bin/env python3
"""Contract test for F4: `channel` + `rpc_channel` (4f R100, 118 KB) moved into `reovim-events`."""
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> None:
    for name in ("channel.rs", "channel_retired.rs", "rpc_channel.rs", "rpc_channel_retired.rs"):
        assert (ROOT / "crates/events/src/event" / name).is_file(), f"crates/events/src/event/{name} must exist"
        assert not (ROOT / "crates/core/src/event" / name).exists(), f"crates/core/src/event/{name} must be moved"

    print("crate_split_events_rpc_channel_contract: OK")


if __name__ == "__main__":
    main()
