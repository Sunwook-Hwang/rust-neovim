#!/usr/bin/env python3
# mode: no-binary (Wave 2 Class A C-field width/bool UB static guard)
"""Static guard preventing C-struct field width and Rust `bool` UB mismatches.

Cross-checks three layers across the workspace:
  1. The scalar/bool descriptors in `crates/base/src/typed_refs.rs` against Neovim's
     authoritative C types in `spec/buffer_defs.h`; their offsets come from the fields that
     `crates/base/src/records.rs` declares.
  2. All `field/load/slot/store/keymap_field/read_field/write_field::<T>(..., CONST)`
     and `.add(CONST).cast::<T>()` / `.byte_add(CONST).cast::<T>()` call sites
     in `crates/**/*.rs` against `typed_refs.rs` (by canonical const name and
     by value-based resolution for struct-tag-prefixed local duplicate consts).
  3. Any offset constant used with conflicting scalar widths or `bool` vs
     non-`bool` types across `crates/**/*.rs` (even if not yet in `typed_refs.rs`).

Fails on any scalar width mismatch (`i16`<->`i32`, `i64`<->`i32`, `bool`<->`i32`,
`bool`<->`u8`, etc.). Runs an internal regression self-test suite on every
invocation (or standalone via `--self-test`) to prove intentional mismatches
are rejected.

Usage:
  python3 tests/c_field_width_ub_guard.py
  python3 tests/c_field_width_ub_guard.py --self-test
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TYPED_REFS_PATH = ROOT / "crates/base/src/typed_refs.rs"
RECORDS_PATH = ROOT / "crates/base/src/records.rs"
BUFFER_DEFS_PATH = ROOT / "spec/buffer_defs.h"
CRATES_DIR = ROOT / "crates"

SCALAR_SIZES: dict[str, int] = {
    "bool": 1,
    "u8": 1,
    "i8": 1,
    "u16": 2,
    "i16": 2,
    "u32": 4,
    "i32": 4,
    "u64": 8,
    "i64": 8,
}

RUST_FAMILY: dict[str, tuple[str, int]] = {
    "bool": ("bool", 1),
    "u8": ("u8/i8", 1),
    "i8": ("u8/i8", 1),
    "u16": ("i16/u16", 2),
    "i16": ("i16/u16", 2),
    "u32": ("i32/u32", 4),
    "i32": ("i32/u32", 4),
    "u64": ("i64/u64", 8),
    "i64": ("i64/u64", 8),
    "usize": ("i64/u64", 8),
    "isize": ("i64/u64", 8),
}

C_TO_RUST_FAMILY: dict[str, tuple[str, int]] = {
    "bool": ("bool", 1),
    "char": ("u8/i8", 1),
    "unsigned char": ("u8/i8", 1),
    "signed char": ("u8/i8", 1),
    "int8_t": ("u8/i8", 1),
    "uint8_t": ("u8/i8", 1),
    "int16_t": ("i16/u16", 2),
    "uint16_t": ("i16/u16", 2),
    "int": ("i32/u32", 4),
    "unsigned int": ("i32/u32", 4),
    "unsigned": ("i32/u32", 4),
    "int32_t": ("i32/u32", 4),
    "uint32_t": ("i32/u32", 4),
    "linenr_T": ("i32/u32", 4),
    "colnr_T": ("i32/u32", 4),
    "schar_T": ("i32/u32", 4),
    "handle_T": ("i32/u32", 4),
    "OptInt": ("i64/u64", 8),
    "int64_t": ("i64/u64", 8),
    "uint64_t": ("i64/u64", 8),
    "long": ("i64/u64", 8),
    "size_t": ("i64/u64", 8),
    "time_t": ("i64/u64", 8),
}

CONST_USIZE_RE = re.compile(
    r"\bconst\s+([A-Z][A-Z0-9_]+)\s*:\s*usize\s*=\s*([0-9_]+)\s*;"
)
# `pub const ROW: Field<WindowTag, i32> = Field::new(|w| &w.row);`, `BoolField<BufferTag> = ..`,
# `NumberField<WindowTag> = window_option!(scroll);`, `Field::new(|b| element(&b.indent_rules, 25))`,
# `fill_char!(17)`
DESCRIPTOR_RE = re.compile(
    r"pub\s+const\s+([A-Z0-9_]+)\s*:\s*(Field|BoolField|NumberField|FlagsField)<(\w+)Tag(?:,\s*([^>]+))?>"
    r"\s*=\s*(?:Field::new\(\|\w\|\s*(?:element\(\s*)?&\w\.([\w.]+)(?:,\s*(\d+)\s*\))?\s*\)"
    r"|window_option!\((\w+)\)|fill_char!\((\d+)\))"
)
KIND_TYPES = {"BoolField": "i32", "NumberField": "i64", "FlagsField": "u32"}
RECORD_RE = re.compile(r"struct (\w+)Record: \d+ \{(.*?)\n\s*\}", re.S)
RECORD_FIELD_RE = re.compile(r"(\d+) => (\w+): ")
C_FIELD_RE = re.compile(
    r"^(bool|char|unsigned char|signed char|int8_t|uint8_t|int16_t|uint16_t|"
    r"int|unsigned int|unsigned|int32_t|uint32_t|linenr_T|colnr_T|OptInt|"
    r"int64_t|uint64_t|long|size_t|schar_T|handle_T|time_t)\s+"
    r"([a-zA-Z_][a-zA-Z0-9_]*)\s*;"
)
HELPER_HEAD_RE = re.compile(
    r"\b(field|load|slot|store|keymap_field|read_field|write_field)\s*::<\s*"
    r"(bool|u8|i8|i16|u16|i32|u32|i64|u64)\s*>\s*\("
)
ADD_CAST_RE = re.compile(
    r"\.(?:byte_)?add\(\s*([A-Za-z0-9_:]+)\s*\)\s*\.cast::<\s*"
    r"(bool|u8|i8|i16|u16|i32|u32|i64|u64)\s*>\s*\(\)"
)
SIMPLE_PATH_RE = re.compile(r"^[A-Za-z0-9_:]+$")


def extract_balanced_args(text: str, open_paren_idx: int) -> tuple[list[str], int] | None:
    """Split top-level comma-separated args starting after `(` at open_paren_idx."""
    depth = 1
    args: list[str] = []
    start = open_paren_idx + 1
    i = start
    limit = min(len(text), open_paren_idx + 500)
    while i < limit:
        ch = text[i]
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
            if depth == 0:
                args.append(text[start:i].strip())
                return args, i + 1
        elif ch == "," and depth == 1:
            args.append(text[start:i].strip())
            start = i + 1
        i += 1
    return None


def guess_tag(const_name: str) -> str | None:
    if const_name.startswith(("WIN_", "WINDOW_", "W_")):
        return "Window"
    if const_name.startswith(("BUF_", "BUFFER_", "B_")):
        return "Buffer"
    if const_name.startswith(("TAB_", "TP_")):
        return "Tabpage"
    return None


def is_width_or_bool_mismatch(actual: str, expected: str) -> bool:
    if actual == expected:
        return False
    return (
        SCALAR_SIZES[actual] != SCALAR_SIZES[expected]
        or actual == "bool"
        or expected == "bool"
    )


def parse_c_buffer_defs(text: str) -> dict[str, str]:
    c_types: dict[str, str] = {}
    for line in text.splitlines():
        cleaned = re.sub(r"//.*", "", line).strip()
        m = C_FIELD_RE.match(cleaned)
        if m:
            c_types[m.group(2)] = m.group(1)
    return c_types


def collect_usize_consts(sources: list[tuple[str, str]]) -> dict[str, set[int]]:
    consts: dict[str, set[int]] = {}
    for _, txt in sources:
        for m in CONST_USIZE_RE.finditer(txt):
            consts.setdefault(m.group(1), set()).add(int(m.group(2).replace("_", "")))
    return consts


def parse_records(records_text: str) -> dict[tuple[str, str], int]:
    """The offset of each field: `("Window", "row")`, an option of a window as `"options.wrap"`."""
    offsets: dict[tuple[str, str], int] = {}
    for m in RECORD_RE.finditer(records_text):
        for at, field in RECORD_FIELD_RE.findall(m.group(2)):
            offsets[m.group(1), field] = int(at)
    start = offsets.get(("Window", "options"), 0)
    for (record, field), at in list(offsets.items()):
        if record == "WindowOption":
            offsets["Window", f"options.{field}"] = start + at
            offsets["Window", f"new_options.{field}"] = offsets.get(("Window", "new_options"), 0) + at
    return offsets


def parse_typed_refs(
    typed_refs_text: str, records_text: str
) -> dict[tuple[str, int], list[tuple[str, str]]]:
    offsets = parse_records(records_text)
    by_tag_val: dict[tuple[str, int], list[tuple[str, str]]] = {}
    for m in DESCRIPTOR_RE.finditer(typed_refs_text):
        fname, kind, tag, declared, field, index, option, fill_char = m.groups()
        rtype = KIND_TYPES.get(kind, declared)
        if rtype not in SCALAR_SIZES:
            continue
        tag = {"SynBlock": "Syntax"}.get(tag, tag)
        field = field or (f"options.{option}" if option else "fill_chars")
        if "." in field and (tag, field) not in offsets:
            continue  # A group of cells (`visual`, `list_chars`): records.rs asserts its layout.
        at = offsets[tag, field] + SCALAR_SIZES[rtype] * int(index or fill_char or 0)
        by_tag_val.setdefault((tag, at), []).append((fname, rtype))
    return by_tag_val


def check_typed_refs_vs_c_header(
    typed_refs_text: str, c_types: dict[str, str]
) -> tuple[int, list[str]]:
    errors: list[str] = []
    checked = 0
    lines = typed_refs_text.splitlines()
    for m in DESCRIPTOR_RE.finditer(typed_refs_text):
        i = typed_refs_text.count("\n", 0, m.start())
        fname, kind, tag, declared = m.group(1, 2, 3, 4)
        rtype = KIND_TYPES.get(kind, declared)
        if rtype not in RUST_FAMILY:
            continue
        doc_lines: list[str] = []
        j = i - 1
        while j >= 0 and lines[j].strip().startswith("///"):
            doc_lines.append(lines[j])
            j -= 1
        doc = "\n".join(doc_lines)
        om = re.search(r"offsetof\([^,]+,\s*([a-zA-Z0-9_.]+)\)|C `([a-zA-Z0-9_.]+)` \(`", doc)
        if not om:
            continue
        cfield = (om.group(1) or om.group(2)).split(".")[-1]
        lookup = cfield
        if cfield not in c_types and cfield.startswith("w_p_"):
            lookup = "wo_" + cfield[4:]
        if lookup in c_types:
            checked += 1
            ct = c_types[lookup]
            if ct in C_TO_RUST_FAMILY and C_TO_RUST_FAMILY[ct] != RUST_FAMILY[rtype]:
                errors.append(
                    f"typed_refs.rs:{i + 1}: {tag}::{fname} declared `{rtype}` "
                    f"but spec/buffer_defs.h has `{ct} {lookup}`"
                )
    return checked, errors


def check_call_sites(
    sources: list[tuple[str, str]],
    consts: dict[str, set[int]],
    tr_by_tag_val: dict[tuple[str, int], list[tuple[str, str]]],
) -> tuple[int, list[str]]:
    errors: list[str] = []
    sites_checked = 0
    const_types_seen: dict[str, dict[str, list[str]]] = {}

    def record_and_check(
        rel_path: str, line_no: int, kind: str, actual_t: str, off_arg: str
    ) -> None:
        nonlocal sites_checked
        if not SIMPLE_PATH_RE.match(off_arg):
            return
        cname = off_arg.split("::")[-1]
        if not re.fullmatch(r"[A-Z][A-Z0-9_]{2,}", cname):
            return
        sites_checked += 1
        const_types_seen.setdefault(cname, {}).setdefault(actual_t, []).append(
            f"{rel_path}:{line_no}"
        )

        gt = guess_tag(cname)
        if gt and cname in consts and len(consts[cname]) == 1:
            val = next(iter(consts[cname]))
            entries = tr_by_tag_val.get((gt, val), [])
            if entries and all(is_width_or_bool_mismatch(actual_t, e[1]) for e in entries):
                exp_desc = ", ".join(f"{gt}::{e[0]}({e[1]})" for e in entries)
                errors.append(
                    f"{rel_path}:{line_no}: {kind} on `{cname}` (={val}) uses `{actual_t}`, "
                    f"expected {exp_desc}"
                )

    for rel_path, txt in sources:
        for m in HELPER_HEAD_RE.finditer(txt):
            helper, actual_t = m.group(1), m.group(2)
            parsed = extract_balanced_args(txt, m.end() - 1)
            if parsed is None:
                continue
            parts, end_idx = parsed
            if len(parts) < 2 and helper != "keymap_field":
                continue
            # `field::<u8>(ptr, OFF)` without dereference (`*`) is a raw byte-pointer helper
            # (e.g. passed to `slice::from_raw_parts`, `.cast()`, `.add()`), not a scalar u8 access.
            if actual_t == "u8" and helper in ("field", "slot"):
                prefix = txt[max(0, m.start() - 4) : m.start()].rstrip()
                if not prefix.endswith("*"):
                    continue
            line_no = txt[: m.start()].count("\n") + 1
            record_and_check(
                rel_path, line_no, f"{helper}::<{actual_t}>", actual_t, parts[-1]
            )

        for m in ADD_CAST_RE.finditer(txt):
            off_arg, actual_t = m.group(1), m.group(2)
            trailing = txt[m.end() : m.end() + 25]
            if actual_t == "u8" and (".cast" in trailing or ".add" in trailing):
                continue
            line_no = txt[: m.start()].count("\n") + 1
            record_and_check(
                rel_path,
                line_no,
                f".add().cast::<{actual_t}>()",
                actual_t,
                off_arg.strip(),
            )

    # Layer 3: catch any single scalar offset const used with conflicting widths/bool
    for cname, tmap in sorted(const_types_seen.items()):
        if len(tmap) <= 1:
            continue
        types = sorted(tmap.keys())
        # Same-width signed/unsigned pairs (e.g. i32 vs u32) are not width/bool UB
        if (
            set(types) <= {"i32", "u32"}
            or set(types) <= {"i64", "u64"}
            or set(types) <= {"i16", "u16"}
            or set(types) <= {"i8", "u8"}
        ):
            continue
        # Only flag if the const actually resolves to a single scalar offset
        if cname in consts and len(consts[cname]) == 1:
            detail = ", ".join(f"{t}@{locs[0]}" for t, locs in sorted(tmap.items()))
            errors.append(
                f"conflicting primitive types for `{cname}` (={next(iter(consts[cname]))}): {detail}"
            )

    return sites_checked, errors


def run_self_tests() -> None:
    sample_c_header = """
    int b_changed;
    int16_t b_kmap_state;
    OptInt wo_cole;
    char w_topline_was_set;
    int w_set_curswant;
    int tp_diff_invalid;
    bool w_locked;
    bool w_botfill;
    """
    c_types = parse_c_buffer_defs(sample_c_header)

    # 1. typed_refs.rs vs spec/buffer_defs.h must catch bool declared for C int
    bad_tr = """
    /// `offsetof(win_T, w_set_curswant)`
    pub const SET_CURSWANT: Field<WindowTag, bool> = Field::new(|w| &w.set_curswant);
    """
    _, tr_errs = check_typed_refs_vs_c_header(bad_tr, c_types)
    assert len(tr_errs) == 1 and "SET_CURSWANT" in tr_errs[0], f"self-test 1 failed: {tr_errs}"

    good_tr = """
    /// `offsetof(buf_T, b_changed)`
    pub const CHANGED: BoolField<BufferTag> = Field::new(|b| &b.changed);
    /// `offsetof(buf_T, b_kmap_state)`
    pub const KEYMAP_STATE: Field<BufferTag, i16> = Field::new(|b| &b.keymap_state);
    /// `offsetof(win_T, w_p_cole)`
    pub const CONCEAL: NumberField<WindowTag> = window_option!(conceal);
    /// `offsetof(win_T, w_topline_was_set)`
    pub const TOPLINE_WAS_SET: Field<WindowTag, u8> = Field::new(|w| &w.topline_was_set);
    /// `offsetof(win_T, w_set_curswant)`
    pub const SET_CURSWANT: Field<WindowTag, i32> = Field::new(|w| &w.set_curswant);
    /// `offsetof(tabpage_T, tp_diff_invalid)`
    pub const DIFF_INVALID: Field<TabpageTag, i32> =
        Field::new(|t| &t.diff_invalid);
    /// `offsetof(win_T, w_locked)`
    pub const LOCKED: Field<WindowTag, bool> = Field::new(|w| &w.locked);
    """
    checked_c, good_tr_errs = check_typed_refs_vs_c_header(good_tr, c_types)
    assert checked_c == 7 and not good_tr_errs, f"self-test 2 failed: {good_tr_errs}"

    consts_src = (
        "consts.rs",
        """
        pub const BUFFER_CHANGED: usize = 208;
        pub const BUFFER_CHANGED_FLAG: usize = 208;
        pub const BUFFER_KEYMAP_STATE: usize = 10944;
        pub const B_KMAP_STATE: usize = 10944;
        pub const WIN_CONCEAL: usize = 1120;
        pub const WINDOW_TOPLINE_WAS_SET: usize = 368;
        pub const W_TOPLINE_WAS_SET: usize = 368;
        pub const WIN_SET_CURSWANT: usize = 128;
        pub const TAB_DIFF_INVALID: usize = 160;
        pub const WIN_LOCKED: usize = 120;
        pub const WINDOW_BOTTOM_FILL: usize = 380;
        """,
    )
    consts = collect_usize_consts([consts_src])
    records = """
    pub struct BufferRecord: 12752 {
        208 => changed: BoolOption,
        10944 => keymap_state: Cell<i16>,
    }
    pub struct WindowRecord: 11016 {
        120 => locked: Cell<bool>,
        128 => set_curswant: Cell<i32>,
        368 => topline_was_set: Cell<u8>,
        808 => options: WindowOptionRecord,
    }
    pub(crate) struct WindowOptionRecord: 1640 {
        312 => conceal: NumberOption,
    }
    pub struct TabpageRecord: 200 {
        160 => diff_invalid: Cell<i32>,
    }
    """
    tr_by_tag_val = parse_typed_refs(good_tr, records)

    # 2. Intentional Class A + sibling UB samples must ALL fail
    bad_cases = [
        ("bool_on_b_changed", "buf.byte_add(BUFFER_CHANGED_FLAG).cast::<bool>().write(false);"),
        ("i32_on_b_kmap_state", "let _ = *keymap_field::<i32>(B_KMAP_STATE);"),
        ("i32_on_w_p_cole", "let _ = load::<i32>(w, WIN_CONCEAL);"),
        ("bool_on_w_topline_was_set", "*field::<bool>(w, W_TOPLINE_WAS_SET) = true;"),
        ("bool_on_w_set_curswant", "*slot::<bool>(w, WIN_SET_CURSWANT) = true;"),
        ("bool_on_tp_diff_invalid", "*field::<bool>(tab, TAB_DIFF_INVALID) = true;"),
        ("i32_on_w_locked", "let _ = load::<i32>(w, WIN_LOCKED);"),
        (
            "conflicting_unmapped_const",
            "let _ = *field::<bool>(w, WINDOW_BOTTOM_FILL); let _ = *field::<i32>(w, WINDOW_BOTTOM_FILL);",
        ),
    ]
    for name, snippet in bad_cases:
        _, errs = check_call_sites(
            [consts_src, (f"{name}.rs", snippet)], consts, tr_by_tag_val
        )
        assert errs, f"self-test `{name}` failed: expected error, got none"

    # 3. Clean matching samples must PASS
    clean_src = (
        "clean.rs",
        """
        buf.byte_add(BUFFER_CHANGED_FLAG).cast::<i32>().write(0);
        let _ = *keymap_field::<i16>(B_KMAP_STATE);
        let _ = load::<i64>(w, WIN_CONCEAL);
        *field::<u8>(w, W_TOPLINE_WAS_SET) = 1;
        *slot::<i32>(w, WIN_SET_CURSWANT) = 1;
        *field::<i32>(tab, TAB_DIFF_INVALID) = 1;
        let _ = load::<bool>(w, WIN_LOCKED);
        let _ = *field::<bool>(w, WINDOW_BOTTOM_FILL);
        """,
    )
    _, clean_errs = check_call_sites(
        [consts_src, clean_src], consts, tr_by_tag_val
    )
    assert not clean_errs, f"self-test clean failed: {clean_errs}"


def main() -> int:
    ap = argparse.ArgumentParser(
        description="Static guard for C-struct field width and Rust bool UB"
    )
    ap.add_argument(
        "--self-test",
        action="store_true",
        help="Run only the built-in regression self-test suite",
    )
    args = ap.parse_args()

    run_self_tests()
    if args.self_test:
        print("PASS c_field_width_ub_guard --self-test (10 regression cases verified)")
        return 0

    typed_refs_text = TYPED_REFS_PATH.read_text(encoding="utf-8")
    c_types = parse_c_buffer_defs(BUFFER_DEFS_PATH.read_text(encoding="utf-8"))

    sources: list[tuple[str, str]] = []
    for rs_file in sorted(CRATES_DIR.rglob("*.rs")):
        sources.append(
            (str(rs_file.relative_to(ROOT)), rs_file.read_text(encoding="utf-8", errors="ignore"))
        )

    consts = collect_usize_consts(sources)
    tr_by_tag_val = parse_typed_refs(typed_refs_text, RECORDS_PATH.read_text(encoding="utf-8"))

    c_checked, c_errors = check_typed_refs_vs_c_header(typed_refs_text, c_types)
    sites_checked, site_errors = check_call_sites(
        sources, consts, tr_by_tag_val
    )

    all_errors = c_errors + site_errors
    if all_errors:
        print(
            f"FAIL c_field_width_ub_guard ({len(all_errors)} C-field width/bool UB mismatch(es)):",
            file=sys.stderr,
        )
        for err in all_errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print(
        f"PASS c_field_width_ub_guard (self_test=10/10, "
        f"typed_refs={sum(map(len, tr_by_tag_val.values()))}, c_header_checked={c_checked}, "
        f"call_sites_checked={sites_checked})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
