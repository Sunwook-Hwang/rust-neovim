#!/usr/bin/env python3
"""Guard contract for crate-split C1 (R1a): pure API/UI ABI data types live in L1.

# mode: static source contract; no editor binary launched
"""
from __future__ import annotations

from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "crates/core/src"

L1_PREFIXES = (
    "options",
    "event",
    "message",
    "startup",
    "autocmd",
    "script",
    "host_tables",
    "value/window",
    "value/fs",
    "value/decode",
    "value/buffer",
    "value/mbyte",
    "value/typval_retired",
)

L1_TO_L5_PREFIXES = L1_PREFIXES + (
    # L2
    "storage",
    "highlight_group",
    "fileio",
    "diff",
    "shada",
    "marktree",
    "highlight",
    "decoration",
    "fold",
    "signs",
    "extmark",
    "linematch",
    # L3
    "spell",
    "regex",
    "quickfix",
    "syntax",
    "search",
    "tag",
    "matches",
    "fuzzy",
    # L4
    "command",
    "completion",
    "runtime",
    "viml",
    "ex_eval",
    "menu",
    "arglist",
    "ex_session",
    "profile",
    "version",
    "value/expression",
    # L5
    "input",
    "cursor",
    "value/normal_mode",
    "value/cindent",
    "value/operators",
    "value/marks",
    "value/indent",
    "value/textobject",
    "value/textformat",
    "value/testing",
    "value/control",
    "value/builtin",
    "value/context",
    "value/deprecated",
    "value/headers",
    "value/normal_events",
)

API_TYPE_RE = re.compile(
    r"\b(?:decoration::(?:\{[^}]*)?Api(?:Object|Data|Array|String|Dict|Error|Pair)|highlight::(?:\{[^}]*)?HlAttrs)\b"
)
UI_ARENA_RE = re.compile(r"\bui::(?:\{[^}]*)?Arena\b")


def matches_any(rel: str, prefixes: tuple[str, ...]) -> bool:
    stem = rel.removesuffix(".rs")
    for p in prefixes:
        if stem == p or stem.startswith(p + "/"):
            return True
    return False


def main() -> int:
    api_object_rs = SRC / "script/api_object.rs"
    api_text = api_object_rs.read_text()
    required_defs = (
        # The plain data types are in reovim-base (L0), whose arena holds them.
        "pub use reovim_base::api_object::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair};",
        "pub struct ApiError",
        "pub struct HlAttrs",
        # One arena type: the UI side names the one of reovim-base (L0).
        "pub use crate::allocation::Arena as UiArena",
    )
    missing = [d for d in required_defs if d not in api_text]
    # A2i moved ApiString to reovim-base (L0); L1 re-exports it.
    base_api_string = (SRC.parent.parent / "base/src/api_string.rs").read_text()
    if (
        "pub use reovim_base::api_string::ApiString" not in api_text
        or "pub struct ApiString" not in base_api_string
    ):
        missing.append("ApiString (reovim_base::api_string re-export)")

    base_api_object = (SRC.parent.parent / "base/src/api_object.rs").read_text()
    for d in ("pub struct ApiArray", "pub union ApiData", "pub struct ApiObject", "pub struct ApiDict", "pub struct ApiPair"):
        if d not in base_api_object:
            missing.append(f"{d} (crates/base/src/api_object.rs)")

    offenders: list[str] = []
    for rs in sorted(SRC.rglob("*.rs")):
        rel = rs.relative_to(SRC).as_posix()
        text = rs.read_text()
        if matches_any(rel, L1_PREFIXES):
            for idx, line in enumerate(text.splitlines(), 1):
                code = line.split("//", 1)[0]
                if API_TYPE_RE.search(code):
                    offenders.append(f"{rel}:{idx}: {code.strip()}")
        if matches_any(rel, L1_TO_L5_PREFIXES):
            for idx, line in enumerate(text.splitlines(), 1):
                code = line.split("//", 1)[0]
                if UI_ARENA_RE.search(code):
                    offenders.append(f"{rel}:{idx}: {code.strip()}")

    if missing or offenders:
        if missing:
            print(f"Missing L1 ABI type definitions in script/api_object.rs: {missing}", file=sys.stderr)
        if offenders:
            print(f"Found {len(offenders)} upward L1-L5 API/Arena type references:", file=sys.stderr)
            for item in offenders[:30]:
                print(f"  {item}", file=sys.stderr)
        return 1

    print("crate_split_c1_api_types_guard: OK (0 upward L1-L5 API/HlAttrs/Arena refs)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
