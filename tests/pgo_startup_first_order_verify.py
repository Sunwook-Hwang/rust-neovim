#!/usr/bin/env python3
"""The PGO order file must put the vanilla startup path first.

The dotfiles vanilla scenario (`--embed --clean` + `nvim_ui_attach`) runs about
1300 functions (1 MiB of code). Ordered hottest-first by the PTY/headless
training, they were spread over 130 16-KiB pages among the 2600 trained
functions. `build_pgo.py` now also trains one `--embed` + `nvim_ui_attach`
session into a separate profile and lists its functions first, so startup
touches about half the code pages.
"""
from __future__ import annotations

import importlib.util
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("build_pgo", ROOT / "scripts" / "build_pgo.py")
assert SPEC is not None and SPEC.loader is not None
build_pgo = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(build_pgo)

order = build_pgo.startup_first_order(["_s1", "_s2"], ["_h1", "_s2", "_h2", "_s1"])
assert order == ["_s1", "_s2", "_h1", "_h2"], order

enc = build_pgo.msgpack_encode
assert enc([0, 1, "nvim_ui_attach", [80, 24, {"ext_linegrid": True}]]) == (
    b"\x94\x00\x01\xaenvim_ui_attach\x93\x50\x18\x81\xacext_linegrid\xc3"
), enc([0, 1, "nvim_ui_attach", [80, 24, {"ext_linegrid": True}]])
assert enc([0, 300, "x" * 40, []]) == b"\x94\x00\xcd\x01\x2c\xd9\x28" + b"x" * 40 + b"\x90"

print("pgo_startup_first_order_verify: ok")
