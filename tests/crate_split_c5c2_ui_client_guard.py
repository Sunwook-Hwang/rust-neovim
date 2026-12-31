#!/usr/bin/env python3
# mode: static-source-check (no nvim runtime)
"""Guard for C5c2: zero upward L1-L5 -> L6 `ui_client` references."""

from __future__ import annotations

import pathlib
import re
import sys

from _core_crates import below_the_facade

ROOT = pathlib.Path(__file__).resolve().parent.parent
CORE = ROOT / "crates" / "core" / "src"

UPWARD_RE = re.compile(r"\b(?:crate::)?ui_client\b")


def main() -> int:
    hits: list[str] = []
    for path in below_the_facade(CORE):
        rel = path.relative_to(CORE).as_posix()
        for lineno, line in enumerate(path.read_text().splitlines(), 1):
            code = line.split("//", 1)[0]
            if UPWARD_RE.search(code):
                hits.append(f"{rel}:{lineno}: {line.strip()}")

    if hits:
        print(f"crate_split_c5c2_ui_client_guard: FAIL ({len(hits)} upward L1-L5 -> L6 ui_client refs)")
        for h in hits[:40]:
            print(f"  {h}")
        return 1

    upcalls = (CORE / "upcalls_l6_ui.rs").read_text()
    checks = (CORE / "upcall_checks_l6_ui.rs").read_text() + "\n" + (CORE / "upcall_checks.rs").read_text()
    cl_decls = list(dict.fromkeys(re.findall(r"fn\s+(reovim_upcall_l6u_(?:cl_|is_)\w+)\s*\(", upcalls)))
    if not cl_decls:
        print("crate_split_c5c2_ui_client_guard: FAIL (no ui_client upcalls declared)")
        return 1
    missing = [
        name for name in cl_decls
        if not re.search(rf"(?:c|check_upcall_l6_ui)!\(\s*{re.escape(name)},", checks)
    ]
    if missing:
        print(f"crate_split_c5c2_ui_client_guard: FAIL (unchecked: {missing})")
        return 1

    print(f"crate_split_c5c2_ui_client_guard: OK (0 upward L1-L5 -> L6 ui_client refs, {len(cl_decls)} upcalls checked)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
