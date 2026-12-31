#!/usr/bin/env python3
# mode: no-binary (Wave 0 unsafe & static mut ratchet guard)
"""Ratchet guard preventing per-crate growth of `unsafe {` blocks, `static mut` items, `unsafe fn` declarations
and safe functions that dereference a raw-pointer parameter.

Scans `crates/<crate>/src/**/*.rs` (excluding `//` line comments) and compares per-crate
counts against `docs/unsafe-ratchet-baseline.json`. Fails if any crate's `unsafe_blocks`,
`static_mut`, `unsafe_fn` or `raw_deref_safe_fn` count exceeds its baseline ceiling (or if a new crate introduces
nonzero counts without being baselined).

`unsafe_fn` counts the places that declare a function its callers must call in an unsafe block:
  - every `unsafe fn NAME` and `unsafe extern "ABI" fn NAME` item: free functions, methods, trait
    methods, and the ones a `macro_rules!` body declares (`unsafe extern "C" fn $name`, also with
    the ABI as a parameter, `unsafe extern $abi fn $name`; counted once per macro arm, not per expansion);
  - not function-pointer types (`unsafe fn(..)`, `Option<unsafe extern "C" fn(..)>`), which name no
    function;
  - not foreign declarations inside `unsafe extern "C" { fn f(); }`: they carry no `unsafe` of
    their own, and when f is ours its definition is already counted;
  - not test code: items under `#[cfg(test)]` / `#[cfg(all(test, ..))]`, including the files of an
    out-of-line `#[cfg(test)] mod name;`.
Comments and string literals are masked first, so prose and generated source text do not count.

`raw_deref_safe_fn` counts the functions that are declared safe yet dereference a raw pointer they are
given, so that safe code could pass them any address. Fix one by typing the argument (`&T`, `&[u8]`, a
typed ref or id), not by declaring it `unsafe fn`. tests/_raw_deref_scan.py says what it sees, macro
expansions included, and what it cannot see; `--list` prints every one.

The Rust that build scripts write is counted apart, per file, under `generated` in the baseline: unsafe
that moves there is still unsafe. The files are the ones that a crate includes from its `OUT_DIR`, read from
the newest build in `target/` that is not older than the build script. Without one the guard says so and
checks the crates only.

Usage:
  python3 tests/unsafe_ratchet_guard.py
  python3 tests/unsafe_ratchet_guard.py --list
  python3 tests/unsafe_ratchet_guard.py --update
"""
from __future__ import annotations

import argparse
import json
import os
import re
import sys
import tempfile
from pathlib import Path

import _raw_deref_scan

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_BASELINE = ROOT / "docs/unsafe-ratchet-baseline.json"

UNSAFE_BLOCK_RE = re.compile(r"\bunsafe\s*\{")
# Exclude lifetime syntax (`&'static mut T`) so only real `static mut` items are counted.
STATIC_MUT_RE = re.compile(r"(?<!')\bstatic\s+mut\b")
# A named (or macro-named) declaration; `fn` followed by `(` is a function-pointer type.
UNSAFE_FN_RE = re.compile(r"\bunsafe\s+(?:extern\s*(?:(?:\"[^\"]*\"|\$\w+)\s*)?)?fn\s+[A-Za-z_$]")
CFG_TEST_RE = re.compile(r"#\[cfg\((?:test|all\((?:[^()\]]*,\s*)?test\s*[,)][^\]]*)\)\]")
TEST_MOD_FILE_RE = re.compile(r"\s*(?:#\[path\s*=\s*\"([^\"]*)\"\]\s*)?(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;")
METRICS = ("unsafe_blocks", "static_mut", "unsafe_fn", "raw_deref_safe_fn")
# Comments, (raw) strings and char literals; the string's quotes are kept so `extern "C"` still reads.
NON_CODE_RE = re.compile(
    r"""//[^\n]*|/\*.*?\*/|\bb?c?r(?P<h>#*)".*?"(?P=h)|"(?:\\.|[^"\\])*"|b?'(?:\\(?:u\{[^}]*\}|x..|.)|[^'\\\n])'""",
    re.S,
)


def _self_test_regexes() -> None:
    assert len(STATIC_MUT_RE.findall(strip_line_comment("pub static mut X: i32 = 0;"))) == 1
    assert len(STATIC_MUT_RE.findall(strip_line_comment("    pub static mut environ: *mut c_void;"))) == 1
    assert len(STATIC_MUT_RE.findall(strip_line_comment("fn f() -> &'static mut T {"))) == 0
    assert len(STATIC_MUT_RE.findall(strip_line_comment("// static mut IGNORED: i32 = 0;"))) == 0
    _self_test_unsafe_fn()


def _self_test_unsafe_fn() -> None:
    counted = """
pub unsafe fn free() {}
    unsafe fn method(&self);
pub(crate) unsafe extern "C-unwind" fn callback(
    arg: i32,
) {}
unsafe extern fn default_abi() {}
macro_rules! m { ($name:ident) => { pub unsafe extern "C" fn $name() {} } }
macro_rules! n { ($abi:literal $name:ident) => { pub unsafe extern $abi fn $name() {} } }
#[cfg(not(test))]
unsafe fn shipped() {}
#[cfg(test)]
mod tests { const OPEN: char = '{'; unsafe fn helper() {} }
unsafe fn after_tests() {}
"""
    assert count_unsafe_fn(counted) == 8, count_unsafe_fn(counted)
    ignored = """
// unsafe fn in_comment() {}
/* unsafe fn in_block_comment() {} */
type Cb = Option<unsafe extern "C" fn(i32)>;
fn takes(f: unsafe fn()) { unsafe { f() } }
unsafe extern "C" { fn foreign(); }
const TEXT: &str = "unsafe fn in_string() {}";
const RAW: &str = r#"unsafe fn in_raw_string() {}"#;
#[cfg(test)]
unsafe fn test_only(x: [u8; 2]) -> u8 { x[0] }
#[cfg(all(test, unix))]
mod unix_tests { unsafe fn helper() {} }
"""
    assert count_unsafe_fn(ignored) == 0, count_unsafe_fn(ignored)
    assert not CFG_TEST_RE.search('#[cfg(all(feature = "x", not(test)))]')
    assert not CFG_TEST_RE.search("#[cfg(any(unix, test))]")


def _self_test_raw_deref() -> None:
    def names(text: str) -> list[str]:
        code = mask_non_code(text)
        found, unexpanded = _raw_deref_scan.scan_crate({Path("a.rs"): (code, test_only_spans(code))})
        assert not unexpanded, unexpanded
        return [name for _, _, name in found]

    counted = """
fn star(p: *const u8) -> u8 { unsafe { *p } }
pub extern "C" fn method(p: *mut Window) { unsafe { p.cast::<u8>().add(4).write(0) } }
fn borrow<T: Copy>(n: i32, mut p: *mut T) { let _ = n; unsafe { p.as_mut() }; }
fn release(p: *mut u8) { unsafe { reovim_xfree(p.cast()) } }
type Handle = *mut Window;
fn aliased(p: Handle) { let q = p.cast::<i32>(); if !q.is_null() { unsafe { *q = 1 } } }
macro_rules! make {
    ($($(#[$m:meta])* $name:ident($($a:ident: $t:ty),* $(,)?) $(-> $r:ty)? $body:block)*) => {
        $($(#[$m])* pub fn $name($($a: $t),*) $(-> $r)? { unsafe { $body } })*
    };
    (each $name:ident, $map:expr) => { make! { $name(p: *mut i32) { *p = $map(1) } } };
}
make! { #[inline] made(n: i32, p: *const i32) -> i32 { *p + n } untouched(n: i32) { n; } }
make!(each nested, |v, | v);
"""
    want = ["star", "method", "borrow", "release", "aliased", "made", "nested"]
    assert names(counted) == want, names(counted)
    ignored = """
unsafe fn declared(p: *const u8) -> u8 { unsafe { *p } }
unsafe extern "C" fn callback(p: *const u8) -> u8 { unsafe { *p } }
fn compares(p: *const u8, q: *const u8) -> bool { p == q }
fn hands_on(p: *const u8) { unsafe { declared(p) }; }
fn typed(p: &u8) -> u8 { *p }
fn other(p: *const u8, q: &Cell) -> u8 { let _ = p; unsafe { *q.get() } }
macro_rules! never_used { ($name:ident) => { fn $name(p: *const u8) -> u8 { unsafe { *p } } } }
#[cfg(test)]
mod tests { fn helper(p: *const u8) -> u8 { unsafe { *p } } }
"""
    assert names(ignored) == [], names(ignored)

    with tempfile.TemporaryDirectory() as tmp:
        source = Path(tmp) / "crates/demo/src/lib.rs"
        source.parent.mkdir(parents=True)
        source.write_text("fn typed(p: &u8) -> u8 { *p }\nfn block(q: *const u8) { unsafe { hold(q) } }\n")
        baseline = scan_workspace(Path(tmp))
        assert compare(baseline, baseline) == ([], [])
        # The same number of blocks, now around a dereference: only the new counter can see it.
        source.write_text("fn typed(p: &u8) -> u8 { *p }\nfn block(q: *const u8) { unsafe { hold(*q) } }\n")
        regressions, _ = compare(scan_workspace(Path(tmp)), baseline)
        assert regressions == ["  demo.raw_deref_safe_fn: 0 -> 1 (+1)"], regressions


def mask_non_code(text: str) -> str:
    def blank(m: re.Match[str]) -> str:
        tok = m.group(0)
        if tok.startswith('"') and "\n" not in tok and len(tok) <= 12 and " " not in tok and "{" not in tok:
            return tok  # an ABI or a #[path]; too short to hold a declaration
        # Only the quotes around a string stay: the char literal '"' opens none, an escaped one closes none.
        ends = () if tok.lstrip("b").startswith("'") else (tok.find('"'), tok.rfind('"'))
        return "".join(ch if ch == "\n" or i in ends else " " for i, ch in enumerate(tok))

    return NON_CODE_RE.sub(blank, text)


def item_end(code: str, start: int) -> int:
    """End of the item that starts at `start`: its closing brace, or the `;` of a body-less item."""
    depth = 0
    for m in re.compile(r"[(\[{}\])]|;").finditer(code, start):
        ch = m.group(0)
        if ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth -= 1
            if depth < 0 or (depth == 0 and ch == "}"):
                return m.end()
        elif depth == 0:
            return m.end()
    return len(code)


def test_only_spans(code: str) -> list[tuple[int, int]]:
    spans: list[tuple[int, int]] = []
    for m in CFG_TEST_RE.finditer(code):
        if not spans or m.start() >= spans[-1][1]:
            spans.append((m.start(), item_end(code, m.end())))
    return spans


def count_unsafe_fn(text: str) -> int:
    code = mask_non_code(text)
    spans = test_only_spans(code)
    return sum(
        not any(start <= m.start() < end for start, end in spans) for m in UNSAFE_FN_RE.finditer(code)
    )


def test_only_files(texts: dict[Path, str]) -> set[Path]:
    """Files reached only through an out-of-line `#[cfg(test)] mod name;`, with their submodules."""
    found: set[Path] = set()
    for rs_file, text in texts.items():
        if "cfg(" not in text:
            continue
        for m in CFG_TEST_RE.finditer(text):
            mod = TEST_MOD_FILE_RE.match(text, m.end())
            if not mod:
                continue
            own_dir = rs_file.parent if rs_file.stem in ("lib", "main", "mod") else rs_file.with_suffix("")
            if mod.group(1):
                roots = [(rs_file.parent / mod.group(1)).resolve()]
            else:
                roots = [own_dir / f"{mod.group(2)}.rs", own_dir / mod.group(2) / "mod.rs"]
            subtree = own_dir / mod.group(2)
            found.update(f for f in texts if f in roots or subtree in f.parents)
    return found


def strip_line_comment(line: str) -> str:
    idx = line.find("//")
    return line if idx == -1 else line[:idx]


def raw_deref_safe_fns(texts: dict[Path, str]) -> list[tuple[Path, int, str]]:
    """(file, line, name) of each safe function of a crate that dereferences a raw-pointer parameter."""
    code = {f: mask_non_code(text) for f, text in texts.items()}
    found, unexpanded = _raw_deref_scan.scan_crate({f: (c, test_only_spans(c)) for f, c in code.items()})
    for invocation in unexpanded:
        print(f"WARN raw_deref_safe_fn cannot expand {invocation}", file=sys.stderr)
    return found


GENERATED_RE = re.compile(r'include!\(concat!\(env!\("OUT_DIR"\), "/([^"]+\.rs)"\)\)')
GENERATED_METRICS = ("unsafe_blocks", "static_mut", "unsafe_fn")


def built_after(out_dir: Path, sources: list[Path]) -> bool:
    """Whether the build script ran after the last change of `sources`: an older build shows older code."""
    ran = max(f.stat().st_mtime for f in [out_dir, *out_dir.parent.iterdir(), *out_dir.iterdir()])
    return ran >= max(f.stat().st_mtime for f in sources)


def scan_generated(repo_root: Path) -> tuple[dict[str, dict[str, int]], list[str]]:
    """The counts of every generated file that a crate includes, and the ones no build has written yet."""
    # Two packages can share a source directory (`crates/state` builds `crates/core/src/state.rs`).
    packages: dict[Path, list[str]] = {}
    generators: dict[str, list[Path]] = {}
    for manifest in (repo_root / "crates").glob("*/Cargo.toml"):
        text = manifest.read_text(encoding="utf-8")
        name = re.search(r'^name = "([^"]+)"', text, re.M)
        lib = re.search(r'^path = "([^"]+\.rs)"', text, re.M)
        if name:
            src = (manifest.parent / (lib.group(1) if lib else "src/lib.rs")).resolve().parent
            packages.setdefault(src, []).append(name.group(1))
            script = manifest.parent / "build.rs"
            code = script.read_text(encoding="utf-8") if script.is_file() else ""
            folders = {manifest.parent / "build_codegen"} | {(manifest.parent / module).parent for module in re.findall(r"#\[path = \"([^\"]+)\"\]", code)}
            generators[name.group(1)] = [script if code else manifest, *(f for d in folders for f in d.glob("*.rs"))]
    target = Path(os.environ.get("CARGO_TARGET_DIR", repo_root / "target"))
    names: set[str] = set()
    newest: dict[str, Path] = {}
    for src, owners in packages.items():
        texts = (f.read_text(encoding="utf-8", errors="ignore") for f in src.rglob("*.rs"))
        included = {name for text in texts for name in GENERATED_RE.findall(text)}
        names |= included
        for owner in owners:
            for out_dir in [*target.glob(f"*/build/{owner}-*/out"), *target.glob(f"*/build/{owner}/*/out")]:
                if not built_after(out_dir, generators[owner]):
                    continue
                for name in included:
                    f = out_dir / name
                    if f.is_file() and (name not in newest or f.stat().st_mtime > newest[name].stat().st_mtime):
                        newest[name] = f
    counts = {}
    for name, f in sorted(newest.items()):
        text = f.read_text(encoding="utf-8", errors="ignore")
        code = mask_non_code(text)
        counts[name] = {
            "unsafe_blocks": len(UNSAFE_BLOCK_RE.findall(code)),
            "static_mut": len(STATIC_MUT_RE.findall(code)),
            "unsafe_fn": count_unsafe_fn(text),
        }
    return counts, sorted(names - newest.keys())


def generated_line(counts: dict[str, dict[str, int]], missing: list[str]) -> str:
    totals = " ".join(f"{m}={sum(c[m] for c in counts.values())}" for m in GENERATED_METRICS)
    files = ", ".join(f"{n} {c['unsafe_blocks']}/{c['unsafe_fn']}" for n, c in counts.items() if any(c.values()))
    text = f"generated Rust ({len(counts)} files, not in the counts above): {totals}"
    if files:
        text += f" [blocks/fn: {files}]"
    if missing:
        text += f"; NOT CHECKED, no build wrote them since their build script changed: {', '.join(missing)}"
    return text


def scan_workspace(repo_root: Path, listing: bool = False) -> dict[str, dict[str, int]]:
    crates_dir = repo_root / "crates"
    per_crate: dict[str, dict[str, int]] = {}
    for crate_path in sorted(crates_dir.iterdir()):
        src_dir = crate_path / "src"
        if not src_dir.is_dir():
            continue
        unsafe_blocks = 0
        static_mut = 0
        texts = {f: f.read_text(encoding="utf-8", errors="ignore") for f in sorted(src_dir.rglob("*.rs"))}
        test_files = test_only_files(texts)
        unsafe_fn = sum(count_unsafe_fn(text) for f, text in texts.items() if f not in test_files)
        raw_deref = raw_deref_safe_fns({f: text for f, text in texts.items() if f not in test_files})
        if listing:
            for path, line, name in raw_deref:
                print(f"{path.relative_to(repo_root)}:{line} {name}")
        for text in texts.values():
            for raw_line in text.splitlines():
                code = strip_line_comment(raw_line)
                if not code:
                    continue
                unsafe_blocks += len(UNSAFE_BLOCK_RE.findall(code))
                static_mut += len(STATIC_MUT_RE.findall(code))
        per_crate[crate_path.name] = {
            "unsafe_blocks": unsafe_blocks,
            "static_mut": static_mut,
            "unsafe_fn": unsafe_fn,
            "raw_deref_safe_fn": len(raw_deref),
        }
    return per_crate


def build_snapshot(per_crate: dict[str, dict[str, int]]) -> dict:
    return {
        "schema": "v0.5.0-unsafe-ratchet-v1",
        "totals": {metric: sum(v[metric] for v in per_crate.values()) for metric in METRICS},
        "crates": per_crate,
    }


def compare(
    current: dict[str, dict[str, int]],
    base_crates: dict[str, dict[str, int]],
    metrics: tuple[str, ...] = METRICS,
) -> tuple[list[str], list[str]]:
    """Lines for the counts above the baseline, and for those below it."""
    regressions: list[str] = []
    improvements: list[str] = []
    for crate, counts in sorted(current.items()):
        base = base_crates.get(crate, {})
        for metric in metrics:
            cur_val = counts[metric]
            base_val = base.get(metric, 0)
            if cur_val > base_val:
                regressions.append(
                    f"  {crate}.{metric}: {base_val} -> {cur_val} (+{cur_val - base_val})"
                )
            elif cur_val < base_val:
                improvements.append(
                    f"  {crate}.{metric}: {base_val} -> {cur_val} ({cur_val - base_val})"
                )
    return regressions, improvements


def main() -> int:
    _self_test_regexes()
    _self_test_raw_deref()
    ap = argparse.ArgumentParser(description="Per-crate unsafe { and static mut ratchet guard")
    ap.add_argument("--baseline", type=Path, default=DEFAULT_BASELINE)
    ap.add_argument("--update", action="store_true", help="Write current counts as the new baseline")
    ap.add_argument("--list", action="store_true", help="Print every function raw_deref_safe_fn counts")
    args = ap.parse_args()

    current = scan_workspace(ROOT, args.list)
    snapshot = build_snapshot(current)
    generated, missing = scan_generated(ROOT)

    if args.update:
        # A file that no build wrote keeps the ceiling it had.
        old = json.loads(args.baseline.read_text(encoding="utf-8")) if args.baseline.is_file() else {}
        kept = {name: old["generated"][name] for name in missing if name in old.get("generated", {})}
        snapshot["generated"] = {**kept, **generated}
        args.baseline.parent.mkdir(parents=True, exist_ok=True)
        args.baseline.write_text(json.dumps(snapshot, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        print(
            f"UPDATED {args.baseline.relative_to(ROOT)}: "
            f"crates={len(current)} unsafe_blocks={snapshot['totals']['unsafe_blocks']} "
            f"static_mut={snapshot['totals']['static_mut']} "
            f"unsafe_fn={snapshot['totals']['unsafe_fn']} "
            f"raw_deref_safe_fn={snapshot['totals']['raw_deref_safe_fn']}"
        )
        print(generated_line(generated, missing))
        return 0

    if not args.baseline.is_file():
        print(f"FAIL unsafe_ratchet_guard: missing baseline {args.baseline}", file=sys.stderr)
        return 1

    baseline = json.loads(args.baseline.read_text(encoding="utf-8"))
    base_crates: dict[str, dict[str, int]] = baseline.get("crates", {})

    regressions, improvements = compare(current, base_crates)
    print(generated_line(generated, missing))
    more, fewer = compare(generated, baseline.get("generated", {}), GENERATED_METRICS)
    regressions += [line.replace("  ", "  generated ", 1) for line in more]
    improvements += [line.replace("  ", "  generated ", 1) for line in fewer]
    if regressions:
        print("FAIL unsafe_ratchet_guard: per-crate unsafe/static mut/unsafe fn/raw deref count increased:", file=sys.stderr)
        for line in regressions:
            print(line, file=sys.stderr)
        print(
            "Reduce unsafe/static mut/unsafe fn or explicitly ratify a baseline update only if justified.",
            file=sys.stderr,
        )
        print(
            "raw_deref_safe_fn: type the argument instead of dereferencing a raw one (--list prints the functions).",
            file=sys.stderr,
        )
        return 1

    totals = snapshot["totals"]
    base_totals = baseline.get("totals", {})
    msg = (
        f"PASS unsafe_ratchet_guard (crates={len(current)}, "
        f"unsafe_blocks={totals['unsafe_blocks']}/{base_totals.get('unsafe_blocks', '?')}, "
        f"static_mut={totals['static_mut']}/{base_totals.get('static_mut', '?')}, "
        f"unsafe_fn={totals['unsafe_fn']}/{base_totals.get('unsafe_fn', '?')}, "
        f"raw_deref_safe_fn={totals['raw_deref_safe_fn']}/{base_totals.get('raw_deref_safe_fn', '?')})"
    )
    print(msg)
    if improvements:
        print(f"  ratchet-down headroom available ({len(improvements)} metrics improved; run --update to tighten)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
