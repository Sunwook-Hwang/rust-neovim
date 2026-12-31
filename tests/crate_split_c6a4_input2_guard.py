#!/usr/bin/env python3
# mode: static-source-check (no nvim runtime)
"""Guard for C6a-4: zero remaining upward L1-L4 -> L5 `input` references (completes 100% of C6a)."""

from __future__ import annotations

import pathlib
import re
import sys

from _core_crates import below_the_facade

ROOT = pathlib.Path(__file__).resolve().parent.parent
CORE = ROOT / "crates" / "core" / "src"

UPWARD_RE = re.compile(r"\binput::")


def main() -> int:
    hits: list[str] = []
    for path in below_the_facade(CORE):
        rel = path.relative_to(CORE).as_posix()
        for lineno, line in enumerate(path.read_text().splitlines(), 1):
            code = line.split("//", 1)[0]
            if UPWARD_RE.search(code) and "reovim_qf_input_" not in code and "quickfix::input" not in code:
                if rel.startswith("quickfix/") and not re.search(r"\bcrate::input::", code):
                    continue
                hits.append(f"{rel}:{lineno}: {line.strip()}")

    if hits:
        print(f"crate_split_c6a4_input2_guard: FAIL ({len(hits)} upward L1-L4 -> L5 input refs)")
        for h in hits[:40]:
            print(f"  {h}")
        return 1

    upcalls_path = CORE / "upcalls_l5_input.rs"
    checks_path = CORE / "upcall_checks_l5_input.rs"
    upcalls = upcalls_path.read_text()
    checks = checks_path.read_text()
    decls = re.findall(r"fn\s+(reovim_upcall_l5i_\w+)\s*\(", upcalls)
    missing = [n for n in decls if not re.search(rf"c!\(\s*{n},", checks)]
    if missing:
        print(f"crate_split_c6a4_input2_guard: FAIL (unchecked upcalls: {missing[:10]})")
        return 1

    print(f"crate_split_c6a4_input2_guard: OK (0 upward L1-L4 -> L5 input refs, {len(decls)} upcalls checked)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
