#!/usr/bin/env python3
# mode: static-source-check (no nvim runtime)
"""Guard for C6a-2: zero upward L1-L4 -> L5 `cursor` references."""

from __future__ import annotations

import pathlib
import re
import sys

from _core_crates import below_the_facade

ROOT = pathlib.Path(__file__).resolve().parent.parent
CORE = ROOT / "crates" / "core" / "src"

UPWARD_RE = re.compile(r"(?<!evaluator::)(?<!file_search::)(?<!ee::)\bcursor::")


def main() -> int:
    hits: list[str] = []
    for path in below_the_facade(CORE):
        rel = path.relative_to(CORE).as_posix()
        for lineno, line in enumerate(path.read_text().splitlines(), 1):
            code = line.split("//", 1)[0]
            if rel == "paths/file_search/mod.rs":
                if re.search(r"\bcrate::cursor::", code):
                    hits.append(f"{rel}:{lineno}: {line.strip()}")
                continue
            if UPWARD_RE.search(code):
                hits.append(f"{rel}:{lineno}: {line.strip()}")

    if hits:
        print(f"crate_split_c6a2_cursor_guard: FAIL ({len(hits)} upward L1-L4 -> L5 cursor refs)")
        for h in hits[:40]:
            print(f"  {h}")
        return 1

    upcalls_path = CORE / "upcalls_l5_cursor.rs"
    checks_path = CORE / "upcall_checks_l5_cursor.rs"
    if not upcalls_path.exists() or not checks_path.exists():
        print("crate_split_c6a2_cursor_guard: FAIL (missing upcalls_l5_cursor.rs or upcall_checks_l5_cursor.rs)")
        return 1
    upcalls = upcalls_path.read_text()
    checks = checks_path.read_text()
    decls = re.findall(r"fn\s+(reovim_upcall_l5c_\w+)\s*\(", upcalls)
    if not decls:
        print("crate_split_c6a2_cursor_guard: FAIL (no L5 cursor upcalls declared)")
        return 1
    missing = [n for n in decls if not re.search(rf"c!\(\s*{n},", checks)]
    if missing:
        print(f"crate_split_c6a2_cursor_guard: FAIL (unchecked upcalls: {missing[:10]})")
        return 1

    print(f"crate_split_c6a2_cursor_guard: OK (0 upward L1-L4 -> L5 cursor refs, {len(decls)} upcalls checked)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
