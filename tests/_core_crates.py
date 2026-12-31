"""Which sources of crates/core/src belong to which crate.

Two crates share that directory: `reovim-state` (root state.rs), which sits below the editor layers, and the
`reovim-core` facade (root lib.rs), which depends on every crate. A layer rule about reovim-state must not be
applied to a file that only the facade compiles, and the `mod` lines say which files those are.
"""
# make-test: skip import-only helper of the crate split guards
from __future__ import annotations

import re
from pathlib import Path

MODULE = re.compile(r"^[ \t]*(?P<attributes>(?:#\[[^\n]*\]\s*)*)(?:pub(?:\([^)]*\))? )?mod (?P<name>\w+);", re.M)
PATH = re.compile(r'#\[path = "([^"]+)"\]')


def modules(root: Path) -> set[Path]:
    """Every source file the crate with this root file compiles, the root included."""
    found: set[Path] = set()
    todo = [(root.resolve(), root.resolve().parent)]
    while todo:
        source, children = todo.pop()
        if source in found:
            continue
        found.add(source)
        for match in MODULE.finditer(source.read_text()):
            name = match["name"]
            if path := PATH.search(match["attributes"]):
                file = (source.parent / path[1]).resolve()
                todo.append((file, file.parent))
            elif (children / f"{name}.rs").exists():
                todo.append((children / f"{name}.rs", children / name))
            elif (children / name / "mod.rs").exists():
                todo.append((children / name / "mod.rs", children / name))
            else:
                raise SystemExit(f"FAIL _core_crates: no file for `mod {name};` of {source}")
    return found


def facade_only(core: Path) -> set[Path]:
    """The files under `core` that only `reovim-core` compiles: it may name every crate, no reference there is upward."""
    return modules(core / "lib.rs") - modules(core / "state.rs")


def below_the_facade(core: Path) -> list[Path]:
    """Every other source under `core`, files taken in with `include!` too: a layer rule holds for all of them."""
    return sorted(set(core.resolve().rglob("*.rs")) - facade_only(core))
