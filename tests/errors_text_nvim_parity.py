#!/usr/bin/env python3
"""Every reovim_base::errors E_* message is a static whose text is nvim 0.12.6's, byte for byte.

Guards the retirement of the C `e_*` globals into crates/base/src/errors.rs:
- each item is `pub static` (callers compare message pointers like C's `msg == e_interr`;
  a `const` &CStr may have a different address at every use, which turned
  "Keyboard interrupt" into "Interrupted", gate-s3-99);
- each text occurs NUL-terminated in the pinned nvim 0.12.6 binary (a mistyped or wrong
  text would not), and no two items share one text (a single identity per message).

Usage: errors_text_nvim_parity.py [nvim-0.12.6-binary]
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ERRORS = ROOT / "crates/base/src/errors.rs"
ITEM = re.compile(r'^pub (static|const) (E_\w+): &CStr =\s*c"((?:[^"\\]|\\.)*)";$', re.M)


def unescape(lit: str) -> bytes:
    return lit.encode().decode("unicode_escape").encode("latin-1")


def main() -> int:
    oracle = Path(sys.argv[1]) if len(sys.argv) > 1 else pinned_nvim()
    src = ERRORS.read_text(encoding="utf-8")
    other = r'#\[cfg\(not\(target_os = "macos"\)\)\]' if sys.platform == "darwin" else r'#\[cfg\(target_os = "macos"\)\]'
    src, left_out = re.subn(other + r"\npub static [^;]*;\n", "", src)
    print(f"errors_text_nvim_parity: {left_out} texts of the other system are left out")
    items = ITEM.findall(src)
    declared = len(re.findall(r"^pub (?:static|const) E_\w+", src, re.M))
    problems = []
    if not items or len(items) != declared:
        problems.append(f"parsed {len(items)} of {declared} E_* items")
    seen: dict[bytes, str] = {}
    for kind, name, lit in items:
        text = unescape(lit)
        if kind != "static":
            problems.append(f"{name} is `{kind}`, must be `static` (pointer identity)")
        if text in seen:
            problems.append(f"{name} duplicates {seen[text]}: {text!r}")
        seen[text] = name
    if oracle.is_file():
        blob = oracle.read_bytes()
        for _, name, lit in items:
            text = unescape(lit)
            if sys.platform == "linux":
                text = text.replace(b"%ll", b"%l")  # `PRId64` and `PRIu64` of glibc
            if b"\0" + text + b"\0" not in blob and text + b"\0" not in blob:
                problems.append(f"{name} text not in nvim 0.12.6: {text!r}")
    if problems:
        print("errors_text_nvim_parity: FAIL\n  " + "\n  ".join(problems))
        return 1
    where = f"texts found in {oracle}" if oracle.is_file() else "no nvim 0.12.6 oracle; text check skipped"
    print(f"errors_text_nvim_parity: ok ({len(items)} statics, unique; {where})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
