#!/usr/bin/env python3
# mode: no-binary (source contract)
"""A script value has what it holds, and nobody holds a borrow of a container but its own module.

`Value` is an enum of owners: whoever has a text, a container or a function makes a value of it with `From`. Only
`crates/lua` still speaks of payloads, kinds as fields and owners that change through `&mut`; the module
`script/bridge_value.rs` turns that into the values of everyone else, and there the text that it lends by address
becomes a text of the value. No other code may use these names.

The content of a container lies behind a cell. `look()` and `change()` borrow it, and the editor ends when something
asks for it meanwhile: a message, a script or the release of a value. So they stay in `core::value`, inside of
operations that end the borrow and hand an old value back; everyone else reads a counted content (`read()`)."""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BRIDGE = "crates/core/src/script/bridge_value.rs"
VALUE = "crates/core/src/value/"
# Where the bridge names are given to `crates/lua`, and the type of its handles in the scope functions it calls.
DOORS = {"crates/core/src/value.rs", "crates/ui/src/api/incoming.rs", "crates/expr/src/value/expression/evaluator/vars.rs"}
NAMES = re.compile(r"\bTypedPayload\b|\bValue::(?:new|with_lock)\b|\bvalue::duplicate_bytes\b|\bvalue::\{[^}]*\bduplicate_bytes\b|\bvalue::owned\b|\bValue::Lent\b")  # fmt: skip
HANDLES = re.compile(r"(?<!mod )\bbridge_value\b(?!::own_texts)")
BORROW = re.compile(r"pub(?:\(([^)]*)\))? fn (look|change)\(&self\)")
INSIDE = "in crate::value"


def wrong_names(name: str, text: str) -> list[str]:
    if name == BRIDGE or name.startswith("crates/lua/") or name in DOORS:
        return []
    found = [*NAMES.finditer(text), *HANDLES.finditer(text)]
    return [f"{name}:{text.count(chr(10), 0, at.start()) + 1}: {at[0]}" for at in found]


def open_borrows(text: str) -> list[str]:
    return [at[2] for at in BORROW.finditer(text) if at[1] != INSIDE]


def main() -> None:
    assert wrong_names("crates/a.rs", "\nlet a = Value::new(TypedPayload::Unknown);") == ["crates/a.rs:2: Value::new", "crates/a.rs:2: TypedPayload"]
    assert wrong_names("crates/a.rs", "use crate::value::{Dict, duplicate_bytes};") and not wrong_names("crates/lua/a.rs", "TypedPayload")
    assert not wrong_names("crates/a.rs", "crate::script::bridge_value::own_texts(args); Value::number(1)")
    assert open_borrows("pub fn look(&self)") == ["look"] and not open_borrows("pub(in crate::value) fn change(&self)")
    found, borrows = [], []
    for path in sorted((ROOT / "crates").rglob("*.rs")):
        name, text = path.relative_to(ROOT).as_posix(), path.read_text()
        found += wrong_names(name, text)
        if name.startswith(VALUE) or name == "crates/core/src/value.rs":
            borrows += [f"{name}: {borrow}" for borrow in open_borrows(text)]
    assert not found, "names of the bridge to crates/lua:\n" + "\n".join(found)
    assert not borrows, "a borrow of a container for other modules:\n" + "\n".join(borrows)
    bridge = (ROOT / BRIDGE).read_text()
    assert bridge.count("unsafe {") == 1, "the bridge reads an address in one place, own_texts()"
    value = (ROOT / "crates/core/src/value.rs").read_text()
    assert re.search(r"\npub enum Value \{", value), "Value is an enum of owners"
    assert not re.search(r"impl Clone for Value\b|Clone[^\n]*\)\]\s*(?:#\[[^\n]*\n)*pub enum Value\b", value), "a copy of a value is counted() or duplicate()"
    assert not re.search(r"\bunsafe\s*\{", value), "a value needs no unsafe code"
    print("value_payload_owner_contract: OK")


if __name__ == "__main__":
    main()
