#!/usr/bin/env python3
"""Pin the value Host field retirement (q3): offset/key-code fields became named
consts and two fn-pointer services became direct calls. Fails if any of them come back."""
import pathlib
import re
import sys

src = pathlib.Path(__file__).resolve().parents[1] / "crates/core/src"
edit_src = src.parents[1] / "edit/src"


def source(rel: str) -> pathlib.Path:
    return src / rel if (src / rel).is_file() else edit_src / rel


def struct_body(rel: str, name: str) -> str | None:
    text = source(rel).read_text()
    m = re.search(r"pub struct " + name + r"\s*\{([^}]*)\}", text, re.S)
    return m.group(1) if m else None


RETIRED = {
    ("value/normal_mode.rs", "NormalHost"): [
        "right_release", "left_mouse", "zero_key", "keypad_enter", "keypad_home",
    ],
    ("value/marks.rs", "MarkHost"): ["win_jump", "win_jump_len", "win_jump_idx"],
    ("value.rs", "ValueHost"): ["cstring", "translate", "hash_remove", "notify"],
    ("value/mbyte.rs", "MbyteHost"): ["io_size"],
    ("regex.rs", "IndentHost"): ["alloc", "free", "strtol", "atoi"],
}
CONSTS = {
    "value/normal_mode.rs": [
        "RIGHT_RELEASE", "LEFT_MOUSE", "ZERO_KEY", "KEYPAD_ENTER", "KEYPAD_HOME",
    ],
}

failures = []
for (rel, name), fields in RETIRED.items():
    body = struct_body(rel, name)
    if body is None:
        continue
    for field in fields:
        if re.search(r"\b" + field + r"\s*:", body):
            failures.append(f"{rel}: {name}.{field} reintroduced")
for rel, names in CONSTS.items():
    text = source(rel).read_text()
    for n in names:
        if not re.search(r"pub(?:\(crate\))? const " + n + r"\s*:", text):
            failures.append(f"{rel}: named const {n} missing")
CALL = re.compile(r"\(\(\*h\.values\)\.(hash_remove|notify)\)\(|\(host\.(hash_remove|notify)\)\(")
for path in [*src.rglob("*.rs"), *edit_src.rglob("*.rs")]:
    for m in CALL.finditer(path.read_text()):
        failures.append(f"{path.name}: ValueHost fn-pointer call {m.group(0)}")

if failures:
    print("\n".join(failures))
    sys.exit(1)
print("value host fields contract: ok")
