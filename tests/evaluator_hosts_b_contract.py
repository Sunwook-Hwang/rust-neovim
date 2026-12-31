#!/usr/bin/env python3
"""Pin the q3 evaluator host cleanup (batch b): retired hosts/fields must not come back."""
import pathlib
import re
import sys

ev = pathlib.Path(__file__).resolve().parents[1] / "crates/expr/src/value/expression/evaluator"
failures = []


def body(rel, name):
    m = re.search(r"pub struct " + name + r"\s*\{([^}]*)\}", (ev / rel).read_text(), re.S)
    return m.group(1) if m else None


for rel, name in [("parser.rs", "ContinuationHost"), ("parser.rs", "UserHost")]:
    if re.search(r"pub struct " + name + r"\b", (ev / rel).read_text()):
        failures.append(f"{rel}: {name} reintroduced")
for rel, name in [("parser.rs", "VariableHost"), ("userfunc.rs", "DefinitionHost"),
                  ("buffer_builtins.rs", "BufferBuiltinHost")]:
    if body(rel, name) is not None:
        failures.append(f"{rel}: {name} regained fields")
for rel, name, fields in [
    ("cursor.rs", "CursorHost", ["virtual_valid", "buffer_number", "window_diff", "visual_mode"]),
    ("remaining_builtins.rs", "Host", ["path_capacity", "menu_all", "user_command", "nospace"]),
]:
    b = body(rel, name) or ""
    failures += [f"{rel}: {name}.{f} reintroduced" for f in fields if re.search(r"\b" + f + r"\s*:", b)]

if failures:
    print("\n".join(failures))
    sys.exit(1)
print("evaluator hosts b contract: ok")
