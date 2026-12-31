#!/usr/bin/env python3
# mode: no-binary (source check)
"""No `&[u8]`, `&str` or byte literal without a NUL is handed to code that reads up to a NUL (#218).

A slice has no terminator, and the pointer of an empty one points nowhere, so `scan(text.as_ptr())`
reads past the text. The check first finds each parameter that is read up to a NUL: it reaches
`CStr::from_ptr`, a `strlen`-like C function or a `*p != 0` loop, directly or through a call it is
handed to. Then no call may pass such a parameter the `.as_ptr()` of a slice parameter or a literal,
unless the call passes the text's `.len()` too. Take a `&CStr` or a `&[u8]` in the callee instead.
A slice in a local variable or a struct field is not seen.
"""

from __future__ import annotations

import re
import sys
from collections import defaultdict
from pathlib import Path

from _raw_deref_scan import FN_RE

ROOT = Path(__file__).resolve().parents[1]
READERS = {
    "from_ptr": {0}, "strlen": {0}, "strchr": {0}, "strrchr": {0}, "strdup": {0}, "atoi": {0}, "getenv": {0},
    "strcmp": {0, 1}, "strcasecmp": {0, 1}, "strstr": {0, 1},
}  # fmt: skip
TEXT = re.compile(
    r"""//[^\n]*|/\*.*?\*/|(?P<raw>[bc]?r(\#*)".*?"\2)|(?P<text>[bc]?"(?:\\.|[^"\\])*")|'(?:\\[^u]|\\x..|\\u\{\w+\}|[^\\'])'""",
    re.S,
)
CALL = re.compile(r"\b(\w+)\s*(?:::<[^()]*>)?\(")
BYTES = re.compile(r"\*(?:const|mut)\s+(?:\w+::)*(?:u8|i8|c_char)\b")
SLICE = re.compile(r"&(?:'\w+\s+)?(?:\[u8\]|str)$")
HANDED_ON = r"\(*%s(?:\.cast(?:_mut|_const)?(?:::<[^>]*>)?\(\)|as\*(?:const|mut)[\w:]+|\))*$"
SLICE_POINTER = re.compile(r"^(?P<name>\w+)(?:\[[^\]]*\])?\.as_ptr\(\)")
LITERAL_POINTER = re.compile(r'^b?"(?P<text>\w*)"\.as_ptr\(\)')


def blank(source: str) -> str:
    """The source, every position kept, with comments and characters blank and strings as `NNN0`."""

    def replace(match: re.Match) -> str:
        found = match.group()
        if not (match["raw"] or match["text"]):
            return re.sub(r"[^\n]", " ", found)
        start = found.index('"') + 1
        end = found.rindex('"')
        terminated = found[0] == "c" or found[start:end].endswith(("\\0", "\\x00"))
        inside = re.sub(r"[^\n]", "N", found[start:end])
        return found[:start].replace("#", " ") + (inside[:-1] + "0" if terminated and inside else inside) + found[end:]

    return TEXT.sub(replace, source)


def closing(source: str, start: int) -> int:
    depth = 0
    for match in re.compile(r"[(\[{]|[)\]}]").finditer(source, start):
        depth += 1 if match.group() in "([{" else -1
        if depth == 0:
            return match.start()
    return len(source) - 1


def split(text: str) -> list[str]:
    parts, depth, start = [], 0, 0
    for index, char in enumerate(text):
        depth += (char in "([{") - (char in ")]}")
        if char == "," and depth == 0:
            parts.append(text[start:index])
            start = index + 1
    return [re.sub(r"\s+", " ", part).strip() for part in [*parts, text[start:]]]


def functions(source: str, path: str) -> list[dict]:
    found = []
    tests = [(m.start(), closing(source, m.end() - 1)) for m in re.finditer(r"#\[cfg\(test\)\]\s*mod \w+\s*\{", source)]
    for match in FN_RE.finditer(source):
        end = closing(source, match.end() - 1)
        brace = re.compile(r"[;{]").search(source, end)
        if brace is None or brace.group() == ";" or any(a < match.start() < b for a, b in tests):
            continue
        parameters = []
        for part in split(source[match.end() : end]):
            name, _, kind = part.partition(":")
            if kind:
                parameters.append((name.removeprefix("mut ").strip(), kind.strip()))
        body = source[brace.start() : closing(source, brace.start())]
        calls = []
        if any(BYTES.search(kind) or SLICE.search(kind) for _, kind in parameters) or '".as_ptr()' in body:
            for call in CALL.finditer(body):
                arguments = split(body[call.end() : closing(body, call.end() - 1)])
                calls.append((call[1], [a.replace(" ", "") for a in arguments], brace.start() + call.start()))
        found.append({"name": match[1], "path": path, "parameters": parameters, "body": body, "calls": calls})
    return found


def readers(found: list[dict]) -> dict[str, set[int]]:
    known = defaultdict(set, {name: set(at) for name, at in READERS.items()})
    pointers = [
        (f, index, re.compile(HANDED_ON % re.escape(name)))
        for f in found
        for index, (name, kind) in enumerate(f["parameters"])
        if BYTES.search(kind)
    ]
    for f, index, _ in pointers:
        name = re.escape(f["parameters"][index][0])
        if re.search(rf"\bwhile\b[^;{{]*\*\s*{name}\b[^;{{]*(?:!=|==)\s*0\b", f["body"]):
            known[f["name"]].add(index)
    changed = True
    while changed:
        changed = False
        for f, index, handed in pointers:
            if index not in known[f["name"]] and any(
                at < len(arguments) and handed.match(arguments[at])
                for name, arguments, _ in f["calls"]
                for at in known.get(name, ())
            ):
                known[f["name"]].add(index)
                changed = True
    return known


def violations(sources: dict[str, str]) -> list[str]:
    blanked = {path: blank(source) for path, source in sources.items()}
    found = [f for path, source in blanked.items() for f in functions(source, path)]
    known, bad = readers(found), []
    for f in found:
        slices = {name for name, kind in f["parameters"] if SLICE.search(kind)}
        for name, arguments, position in f["calls"]:
            for index in known.get(name, ()):
                argument = arguments[index] if index < len(arguments) else ""
                pointer, literal = SLICE_POINTER.match(argument), LITERAL_POINTER.match(argument)
                if pointer and pointer["name"] in slices:
                    text = pointer["name"]
                    if any(f"{text}.len()" in a for at, a in enumerate(arguments) if at != index):
                        continue
                elif literal is None or literal["text"].endswith("0"):
                    continue
                line = blanked[f["path"]].count("\n", 0, position) + 1
                bad.append(f"{f['path']}:{line}: {f['name']}() passes {argument} to {name}(), which reads up to a NUL")
    return bad


SELF_TEST = """
unsafe fn scan(p: *const u8) -> usize { CStr::from_ptr(p.cast()).count_bytes() }
unsafe fn outer(flag: bool, q: *const u8) -> usize { scan(q) }
fn bounded(text: &[u8]) { outer_len(text.as_ptr(), text.len()) }
unsafe fn outer_len(p: *const u8, len: usize) { let _ = (len, scan(p)); }
fn good() { outer(true, b"x\\0".as_ptr()); outer(true, c"x".as_ptr().cast()); }
fn bad_slice(text: &[u8]) { outer(true, text.as_ptr()); }
fn bad_tail(text: &str) { scan(text[text.len() - 1..].as_ptr().cast()); }
fn bad_literal() { outer(true, b"x".as_ptr()); }
"""


def main() -> None:
    names = re.findall(r": (\w+)\(\) passes", "\n".join(violations({"self": SELF_TEST})))
    assert names == ["bad_slice", "bad_tail", "bad_literal"], names
    paths = [p for p in sorted((ROOT / "crates").rglob("*.rs")) if "target" not in p.parts and "tests" not in p.parts]
    bad = violations({str(p.relative_to(ROOT)): p.read_text(encoding="utf-8") for p in paths})
    if bad:
        sys.exit("\n".join([*bad, f"FAIL: {len(bad)} texts without a NUL are read up to a NUL"]))
    print(f"PASS: no slice or literal without a NUL is read up to a NUL in {len(paths)} files")


if __name__ == "__main__":
    main()
