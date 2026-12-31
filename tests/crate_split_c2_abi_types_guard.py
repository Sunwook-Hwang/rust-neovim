#!/usr/bin/env python3
"""Guard contract for crate-split C2 (R1a): core L3/L4/L5/L6 ABI structs live in L1 value::abi_types.

# mode: static source contract; no editor binary launched
"""
from __future__ import annotations

from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "crates/core/src"

L1_PREFIXES = (
    "options", "event", "message", "startup", "autocmd", "script", "host_tables",
    "value/window", "value/fs", "value/decode", "value/buffer", "value/mbyte",
    "value/typval_retired", "value/abi_types",
)
L2_PREFIXES = (
    "storage", "highlight_group", "fileio", "diff", "shada", "marktree",
    "highlight", "decoration", "fold", "signs", "extmark", "linematch",
)
L3_PREFIXES = ("spell", "regex", "quickfix", "syntax", "search", "tag", "matches", "fuzzy")
L4_PREFIXES = (
    "command", "completion", "runtime", "viml", "ex_eval", "menu", "arglist",
    "ex_session", "profile", "version", "value/expression",
)
L5_PREFIXES = (
    "input", "cursor", "value/normal_mode", "value/cindent", "value/operators",
    "value/marks", "value/indent", "value/textobject", "value/textformat",
    "value/testing", "value/control", "value/builtin", "value/context",
    "value/deprecated", "value/headers", "value/normal_events",
)

CHECKS: list[tuple[tuple[str, ...], re.Pattern[str], str]] = [
    # L1-L2 must not reach into L3 for Program, Match, Pattern
    (
        L1_PREFIXES + L2_PREFIXES,
        re.compile(r"\b(?:regex::(?:\{[^}]*)?(?:Prog|Match)|search::patterns::(?:\{[^}]*)?Pattern)\b"),
        "L1-L2 -> L3 ABI type",
    ),
    # L1-L3 must not reach into L4 for ScriptContext, Exarg
    (
        L1_PREFIXES + L2_PREFIXES + L3_PREFIXES,
        re.compile(r"\b(?:value::expression::evaluator::parser::(?:\{[^}]*)?ScriptContext|command::ranges::(?:\{[^}]*)?Exarg)\b"),
        "L1-L3 -> L4 ABI type",
    ),
    # L1-L4 must not reach into L5 for Mark, ExtendedMark, SavedRedo, SavedTypeahead, TypeBuffer, OperatorArguments
    (
        L1_PREFIXES + L2_PREFIXES + L3_PREFIXES + L4_PREFIXES,
        re.compile(
            r"\b(?:value::marks::(?:\{[^}]*)?(?:Mark|ExtendedMark)"
            r"|input::buffer::(?:\{[^}]*)?(?:SavedRedo|SavedTypeahead|TypeBuffer|OperatorArguments))\b"
        ),
        "L1-L4 -> L5 ABI type",
    ),
    # L1-L5 must not reach into L6 for screen::WIN_RIGHTLEFT
    (
        L1_PREFIXES + L2_PREFIXES + L3_PREFIXES + L4_PREFIXES + L5_PREFIXES,
        re.compile(r"\bscreen::(?:\{[^}]*)?WIN_RIGHTLEFT\b"),
        "L1-L5 -> L6 constant",
    ),
]


def matches_any(rel: str, prefixes: tuple[str, ...]) -> bool:
    stem = rel.removesuffix(".rs")
    for p in prefixes:
        if stem == p or stem.startswith(p + "/"):
            return True
    return False


def reexported_from_base(definition: str, abi_text: str) -> bool:
    """`Mark`/`MarkView` moved further down into L0 `reovim-base`; abi_types re-exports them."""
    name = definition.rsplit(" ", 1)[1]
    base = (ROOT / "crates/base/src/lib.rs").read_text()
    return bool(
        re.search(rf"^pub struct {name}\b", base, re.M)
        and re.search(rf"^pub use reovim_base::(?:\{{[^}}]*\b{name}\b|{name};)", abi_text, re.M)
    )


def main() -> int:
    abi_rs = SRC / "value/abi_types.rs"
    missing: list[str] = []
    required_defs = (
        "pub struct Program",
        "pub struct Match",
        "pub struct SearchOffset",
        "pub struct MarkView",
        "pub struct Mark",
        "pub struct OperatorArguments",
        "pub use reovim_base::options_consts::OptionContext as ScriptContext",
        "pub struct Exarg",
    )
    if not abi_rs.is_file():
        missing = list(required_defs)
    else:
        abi_text = abi_rs.read_text()
        missing = [
            d
            for d in required_defs
            if d not in abi_text
            and not (d == "pub struct Program" and "pub use reovim_text::regex_engine::Program" in abi_text)
            and not (d == "pub struct Match" and "pub use reovim_text::regex_types::Match" in abi_text)
            and not reexported_from_base(d, abi_text)
            and not (d == "pub struct Exarg" and "pub use super::ex_command::Exarg;" in abi_text)
        ]

    offenders: list[str] = []
    for rs in sorted(SRC.rglob("*.rs")):
        rel = rs.relative_to(SRC).as_posix()
        lines = rs.read_text().splitlines()
        for prefixes, pat, label in CHECKS:
            if not matches_any(rel, prefixes):
                continue
            for idx, line in enumerate(lines, 1):
                code = line.split("//", 1)[0]
                if pat.search(code):
                    offenders.append(f"[{label}] {rel}:{idx}: {code.strip()}")

    if missing or offenders:
        if missing:
            print(f"Missing L1 ABI definitions in value/abi_types.rs: {missing}", file=sys.stderr)
        if offenders:
            print(f"Found {len(offenders)} upward ABI type/constant references:", file=sys.stderr)
            for item in offenders[:30]:
                print(f"  {item}", file=sys.stderr)
        return 1

    print("crate_split_c2_abi_types_guard: OK (0 upward L1-L5 core ABI type/constant refs)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
