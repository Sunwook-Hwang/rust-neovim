#!/usr/bin/env python3
# mode: static-source-check (no nvim runtime)
"""Guard for C6b-1b: zero upward L0-L3 -> L4 `command` refs (completes 100% of C6b slice 1)."""

from __future__ import annotations

import pathlib
import re
import sys

from _core_crates import below_the_facade

ROOT = pathlib.Path(__file__).resolve().parent.parent
CORE = ROOT / "crates" / "core" / "src"

PAT_DIRECT = re.compile(r"\bcrate::command\b")
PAT_GROUP = re.compile(r"use\s+crate::\{([^;]*)\};", re.S)


def main() -> int:
    hits: list[str] = []
    for path in below_the_facade(CORE):
        rel = path.relative_to(CORE).as_posix()
        text = path.read_text()
        for lineno, line in enumerate(text.splitlines(), 1):
            code = line.split("//", 1)[0]
            if PAT_DIRECT.search(code):
                hits.append(f"{rel}:{lineno}: {line.strip()}")
        for m in PAT_GROUP.finditer(text):
            body = m.group(1)
            depth, start = 0, 0
            items = []
            for idx, ch in enumerate(body):
                if ch == "{":
                    depth += 1
                elif ch == "}":
                    depth -= 1
                elif ch == "," and depth == 0:
                    items.append((start, body[start:idx]))
                    start = idx + 1
            items.append((start, body[start:]))
            for off, item in items:
                head = item.strip().split("::", 1)[0].split(" ", 1)[0]
                if head == "command":
                    ln = text[: m.start(1) + off].count("\n") + 1
                    hits.append(f"{rel}:{ln}: {item.strip()}")

    if hits:
        print(f"crate_split_c6b1b_eval_command_guard: FAIL ({len(hits)} upward L0-L3 -> L4 command refs)")
        for h in hits[:40]:
            print(f"  {h}")
        return 1

    upcalls = (CORE / "upcalls_l4_eval.rs").read_text()
    checks = (CORE / "upcall_checks_l4_eval.rs").read_text()
    # B7: downcalls defined in reovim-eval are type-checked by the core facade.
    b7_checks = CORE / "upcall_checks_l4_eval_b7.rs"
    if b7_checks.exists():
        checks += b7_checks.read_text()
    # B8: downcalls into reovim-command are type-checked in upcall_checks_l4_eval_b8.rs.
    b8_checks = CORE / "upcall_checks_l4_eval_b8.rs"
    if b8_checks.exists():
        checks += b8_checks.read_text()
    # B9: downcalls into reovim-expr are type-checked in upcall_checks_l4_eval_b9.rs.
    b9_checks = CORE / "upcall_checks_l4_eval_b9.rs"
    if b9_checks.exists():
        checks += b9_checks.read_text()
    # Each checking macro (`c!`, and `cf!`/`crt!` for downcalls defined in reovim-features and
    # reovim-runtime) pins the declaration and the definition to the same signature.
    check_macros = "|".join(re.findall(r"macro_rules!\s+(\w+)", checks)) or "c"
    decls = re.findall(r"fn\s+(reovim_upcall_l4e_\w+)\s*\(", upcalls)
    missing = [
        n for n in decls if not re.search(rf'\b(?:{check_macros})!\(\s*(?:"Rust"\s+)?{n},', checks)
    ]
    if missing:
        print(f"crate_split_c6b1b_eval_command_guard: FAIL (unchecked upcalls: {missing[:10]})")
        return 1

    print(f"crate_split_c6b1b_eval_command_guard: OK (0 upward L0-L3 -> L4 command refs, {len(decls)} upcalls checked)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
