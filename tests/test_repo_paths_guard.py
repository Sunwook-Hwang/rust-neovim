#!/usr/bin/env python3
# mode: static-source-check (no nvim runtime)
"""Guard: fail when any Makefile test command or tests/**/*.py references a
non-existent repo path (e.g. stale `crates/core/src/...` after crate-split moves).
"""

from __future__ import annotations

import ast
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

# Pure-move verification scripts intentionally assert `not old_path.exists()`.
MOVE_GUARDS = re.compile(
    r"^tests/(?:"
    r"(?:base_l0|state_l1|storage_l2|text_l3|eval_l4|edit_l5|ui_l6|runtime_l8)_.*_verify"
    r"|crate_split_.*_pure_move_contract"
    r"|crate_split_lever_verify"
    r")\.py$"
)

MAKEFILE_TEST_RE = re.compile(r"\b(tests/[A-Za-z0-9_./-]+\.(?:py|sh|vim|lua|scm))\b")


def _extract_div_parts(node: ast.AST, temp_vars: set[str]) -> tuple[str | None, list[str]]:
    parts: list[str] = []
    cur = node
    while isinstance(cur, ast.BinOp) and isinstance(cur.op, ast.Div):
        if isinstance(cur.right, ast.Constant) and isinstance(cur.right.value, str):
            parts.append(cur.right.value)
            cur = cur.left
        else:
            return None, []
    if not parts:
        return None, []
    parts.reverse()
    if isinstance(cur, ast.Name):
        return cur.id, parts
    if isinstance(cur, ast.Call) and any(
        isinstance(a, ast.Name) and a.id in temp_vars for a in cur.args
    ):
        return "__TEMP__", []
    return None, parts


def _is_guarded_or_fallback(
    node: ast.AST,
    parent: dict[ast.AST, ast.AST],
    guarded_vars: set[str],
) -> bool:
    cur: ast.AST | None = node
    for _ in range(6):
        par = parent.get(cur) if cur is not None else None
        if par is None:
            break
        # Direct `.exists()` / `.is_file()` / `.is_dir()` check on the path expression.
        if isinstance(par, ast.Attribute) and par.attr in ("exists", "is_file", "is_dir"):
            return True
        # Tuple/list of candidate paths in a comprehension or loop that checks is_file/is_dir/exists.
        if isinstance(par, (ast.Tuple, ast.List)):
            outer = parent.get(par)
            if isinstance(outer, ast.comprehension):
                comp = parent.get(outer)
                if comp is not None and any(
                    isinstance(x, ast.Attribute) and x.attr in ("exists", "is_file", "is_dir")
                    for x in ast.walk(comp)
                ):
                    return True
            if isinstance(outer, ast.For):
                if any(
                    isinstance(x, ast.Attribute) and x.attr in ("exists", "is_file", "is_dir")
                    for x in ast.walk(outer)
                ):
                    return True
        # Assigned to a variable that is immediately guarded by `if ... var.is_file()/is_dir()/exists()`.
        if (
            isinstance(par, ast.Assign)
            and len(par.targets) == 1
            and isinstance(par.targets[0], ast.Name)
            and par.targets[0].id in guarded_vars
        ):
            return True
        cur = par
    return False


def _collect_guarded_vars(scope: ast.AST) -> set[str]:
    guarded: set[str] = set()
    for n in ast.walk(scope):
        if isinstance(n, ast.If):
            for x in ast.walk(n.test):
                if (
                    isinstance(x, ast.Attribute)
                    and x.attr in ("exists", "is_file", "is_dir")
                    and isinstance(x.value, ast.Name)
                ):
                    guarded.add(x.value.id)
    return guarded


def _collect_temp_vars(scope: ast.AST) -> set[str]:
    temps: set[str] = set()
    for n in ast.walk(scope):
        if isinstance(n, ast.With):
            for item in n.items:
                if (
                    isinstance(item.context_expr, ast.Call)
                    and "TemporaryDirectory" in ast.dump(item.context_expr.func)
                    and isinstance(item.optional_vars, ast.Name)
                ):
                    temps.add(item.optional_vars.id)
        if isinstance(n, ast.Assign) and len(n.targets) == 1 and isinstance(n.targets[0], ast.Name):
            # e.g. `root = Path(td)` or `spell = Path(td)` where `td` is a temp var
            if isinstance(n.value, ast.Call) and any(
                isinstance(a, ast.Name) and a.id in temps for a in n.value.args
            ):
                temps.add(n.targets[0].id)
            if isinstance(n.value, ast.Name) and n.value.id in temps:
                temps.add(n.targets[0].id)
    return temps


def _scan_scope(
    scope: ast.AST,
    rel_file: str,
    parent: dict[ast.AST, ast.AST],
    inherited_vars: dict[str, str],
    inherited_temps: set[str],
    missing: list[str],
) -> int:
    checked = 0
    var_paths = dict(inherited_vars)
    temp_vars = set(inherited_temps) | _collect_temp_vars(scope)
    for tv in temp_vars:
        var_paths.pop(tv, None)
    guarded_vars = _collect_guarded_vars(scope)

    # First pass over direct statements in this scope (not descending into nested defs yet)
    body = getattr(scope, "body", [])
    nested_defs: list[ast.AST] = []

    def walk_non_def(node: ast.AST):
        if node is not scope and isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            nested_defs.append(node)
            return
        if isinstance(node, ast.Assign) and len(node.targets) == 1 and isinstance(node.targets[0], ast.Name):
            tname = node.targets[0].id
            if tname not in temp_vars:
                base, parts = _extract_div_parts(node.value, temp_vars)
                if base == "__TEMP__":
                    temp_vars.add(tname)
                elif parts and base not in temp_vars:
                    if base in var_paths:
                        joined = "/".join([var_paths[base]] + parts)
                    elif parts[0] == "crates" or parts[0].startswith("crates/"):
                        joined = "/".join(parts)
                    else:
                        joined = None
                    if joined and joined.startswith("crates/"):
                        var_paths[tname] = joined
        for ch in ast.iter_child_nodes(node):
            walk_non_def(ch)

    for stmt in body:
        walk_non_def(stmt)

    # Second pass: validate outermost Div expressions and Path("crates/...") calls in this scope
    def check_non_def(node: ast.AST):
        nonlocal checked
        if node is not scope and isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            return
        if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Div):
            par = parent.get(node)
            if not (isinstance(par, ast.BinOp) and isinstance(par.op, ast.Div) and par.left is node):
                if not _is_guarded_or_fallback(node, parent, guarded_vars):
                    base, parts = _extract_div_parts(node, temp_vars)
                    if parts and base not in temp_vars and base != "__TEMP__":
                        if base in var_paths:
                            joined = "/".join([var_paths[base]] + parts)
                        elif parts[0] == "crates" or parts[0].startswith("crates/"):
                            joined = "/".join(parts)
                        else:
                            joined = None
                        if (
                            joined
                            and joined.startswith("crates/")
                            and not any(c in joined for c in ("*", "{", "<", "%"))
                        ):
                            checked += 1
                            if not (ROOT / joined).exists():
                                missing.append(f"{rel_file}:{node.lineno}: missing repo path `{joined}`")
        for ch in ast.iter_child_nodes(node):
            check_non_def(ch)

    for stmt in body:
        check_non_def(stmt)

    for nd in nested_defs:
        checked += _scan_scope(nd, rel_file, parent, var_paths, temp_vars, missing)
    return checked


def check_makefile() -> tuple[int, list[str]]:
    missing: list[str] = []
    checked = 0
    for lineno, line in enumerate((ROOT / "Makefile").read_text().splitlines(), 1):
        code = line.split("#", 1)[0]
        for m in MAKEFILE_TEST_RE.finditer(code):
            rel = m.group(1)
            if "*" in rel or "$" in rel:
                continue
            checked += 1
            if not (ROOT / rel).exists():
                missing.append(f"Makefile:{lineno}: missing test file `{rel}`")
    return checked, missing


def main() -> int:
    mk_checked, missing = check_makefile()
    py_checked = 0
    for path in sorted(ROOT.glob("tests/**/*.py")):
        rel_file = path.relative_to(ROOT).as_posix()
        if MOVE_GUARDS.match(rel_file):
            continue
        try:
            tree = ast.parse(path.read_text(), filename=rel_file)
        except SyntaxError:
            continue
        parent: dict[ast.AST, ast.AST] = {}
        for n in ast.walk(tree):
            for ch in ast.iter_child_nodes(n):
                parent[ch] = n
        py_checked += _scan_scope(tree, rel_file, parent, {}, set(), missing)

    if missing:
        print(f"test_repo_paths_guard: FAIL ({len(missing)} stale repo path ref(s))")
        for item in missing[:50]:
            print(f"  {item}")
        return 1

    print(
        f"test_repo_paths_guard: OK ({mk_checked} Makefile test refs, {py_checked} Python crates/* path refs verified)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
