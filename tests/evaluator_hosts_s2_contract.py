#!/usr/bin/env python3
"""Pin the q3 s2 / Wave 1B cleanup: ExpressionHost/TextHost/UserFunctionHost stay removed."""
import pathlib
import re
import sys

ev = pathlib.Path(__file__).resolve().parents[1] / "crates/expr/src/value/expression"
failures = []

for rel, init_rel, name, static in [
    ("../expression.rs", "../expression.rs", "ExpressionHost", "reovim_expression_host"),
    ("text.rs", "text_retired.rs", "TextHost", "reovim_text_host"),
    ("evaluator/userfunc.rs", "evaluator/userfunc_retired.rs", "UserFunctionHost",
     "reovim_user_function_host"),
]:
    text = (ev / rel).read_text()
    init = (ev / init_rel).read_text()
    if re.search(r"pub struct " + name + r"\b", text):
        failures.append(f"{rel}: {name} must stay removed")
    if re.search(r"\bstatic " + static + r"\b", init):
        failures.append(f"{init_rel}: {static} must stay removed")

if failures:
    print("\n".join(failures))
    sys.exit(1)
print("evaluator hosts s2 contract: ok")
