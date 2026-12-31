#!/usr/bin/env python3
"""Pin the q3 s1 / Wave 1B evaluator host cleanup: EvaluatorHost/VarRuntimeHost stay removed."""
import pathlib
import re
import sys

ev = pathlib.Path(__file__).resolve().parents[1] / "crates/expr/src/value/expression"
failures = []
retired = (ev / "evaluator/vars_retired.rs").read_text()

for rel, name, static in [
    ("evaluator.rs", "EvaluatorHost", "reovim_evaluator_host"),
    ("evaluator/vars.rs", "VarRuntimeHost", "reovim_var_runtime_host"),
]:
    text = (ev / rel).read_text()
    if re.search(r"pub struct " + name + r"\b", text):
        failures.append(f"{rel}: {name} must stay removed")
    if re.search(r"\bstatic " + static + r"\b", retired):
        failures.append(f"vars_retired.rs: {static} must stay removed")

if failures:
    print("\n".join(failures))
    sys.exit(1)
print("evaluator hosts s1 contract: ok")
