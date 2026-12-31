"""Pin Phase 7G: value/ calls crate:: paths directly instead of extern blocks and host fn tables."""
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "crates/core/src"
EDIT_SRC = ROOT / "crates/edit/src"
EXPR_SRC = ROOT / "crates/expr/src"
# Batch 25/26-owned files are not covered here.
EXCLUDED = ("value/window", "evaluator/retired.rs", "evaluator/retired/hosts.rs", "funcs_retired")
ALLOWED_EXTERN: dict[str, set[str]] = {}
BLOCK = re.compile(r'(?:unsafe\s+)?extern\s+"C(?:-unwind)?"\s*\{([^}]*)\}', re.S)


def struct_body(rel: str, name: str) -> str:
    base = next((b for b in (SRC, EXPR_SRC) if (b / rel).is_file()), EDIT_SRC)
    text = (base / rel).read_text()
    m = re.search(r"pub(?:\([^)]+\))?\s+struct\s+" + name + r"\s*\{([^}]*)\}", text, re.S)
    return m.group(1) if m else ""


def main() -> None:
    paths = [(SRC, p) for p in (SRC / "value").rglob("*.rs")]
    paths += [(EDIT_SRC, p) for p in (EDIT_SRC / "value").rglob("*.rs")]
    paths += [(EXPR_SRC, p) for p in (EXPR_SRC / "value").rglob("*.rs")]
    for base, path in sorted(paths):
        rel = path.relative_to(base).as_posix()
        if any(e in rel for e in EXCLUDED):
            continue
        for block in BLOCK.finditer(path.read_text()):
            names = set(re.findall(r"\b(?:fn|static(?:\s+mut)?)\s+(\w+)", block.group(1)))
            extra = names - ALLOWED_EXTERN.get(rel, set())
            assert not extra, f"{rel}: internal extern items reintroduced: {sorted(extra)}"
    fn_ptr = re.compile(r'\b(\w+)\s*:\s*(?:Option<)?unsafe\s+extern\s+"C(?:-unwind)?"\s+fn')
    for rel, name in [
        ("value/expression/evaluator.rs", "EvaluatorHost"),
        ("value/normal_mode.rs", "NormalHost"),
        ("value/marks.rs", "MarkHost"),
        ("value/operators.rs", "OpsHost"),
        ("value/indent.rs", "IndentEditHost"),
    ]:
        left = fn_ptr.findall(struct_body(rel, name))
        assert not left, f"{name} regained fn-pointer fields: {left}"
    for rel, name, gone in [
        ("value/normal_mode.rs", "NormalHost", ["op_type", "cap_cmdchar", "buf_op_start", "win_cursor"]),
        ("value/marks.rs", "MarkHost", ["buf_lines", "buf_fullname", "win_topline"]),
        ("value/expression/evaluator/vars.rs", "VarRuntimeHost", ["count", "reset_count"]),
    ]:
        body = struct_body(rel, name)
        for field in gone:
            assert not re.search(r"\b" + field + r"\s*:", body), f"{name}.{field} offset field is back"
    value_rs = struct_body("value.rs", "ValueHost")
    for field in ["func_ref", "lock", "hash_add", "breakcheck"]:
        assert not re.search(r"\b" + field + r"\s*:", value_rs), f"ValueHost.{field} is back"
    assert not (ROOT / "tests/evaluator_layout.py").exists(), "evaluator_layout harness is retired"
    assert "reovim_evaluator_layout" not in (ROOT / "crates/expr/src/value/expression/evaluator.rs").read_text()
    assert "evaluator_layout" not in (ROOT / "Makefile").read_text()
    print("value boundary phase 7G: ok")


if __name__ == "__main__":
    main()
