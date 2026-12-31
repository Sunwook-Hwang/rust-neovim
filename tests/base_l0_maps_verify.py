#!/usr/bin/env python3
# mode: rust
"""L0 ApiString and garray live in reovim-base; the records of C, `garray_T`, `Set(K)` and `Map(K, V)`, serve the C names only.

Our own code has `Vec` and `HashMap`: the arrays of these records are memory of `xmalloc` whose count stands in a field
that a C caller may write, so each reader of one needs `unsafe`.
"""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    for old in ("crates/base/src/maps.rs", "crates/core/src/maps.rs"):
        if (ROOT / old).exists():
            fail(f"{old} is back: the tables of the C names are crates/core/src/foundations/map_tables.rs")
    # Who may name them. crates/lua only asserts the size of `GArray` and is not edited.
    owners = {
        r"\bmap_tables\b": {"core/src/foundations.rs", "core/src/foundations/map_retired.rs", "core/src/foundations/map_tables.rs"},
        r"\bGArray\b": {"base/src/garray.rs", "lua/src/lua/executor_retired.rs"},
        r"\bgarray(_retired)?::": {"base/src/garray.rs", "base/src/garray_retired.rs", "lua/src/lua/executor_retired.rs"},
    }
    for path in sorted((ROOT / "crates").glob("*/src/**/*.rs")):
        code = re.sub(r"//.*", "", path.read_text())
        for name, files in owners.items():
            if re.search(name, code) and path.relative_to(ROOT / "crates").as_posix() not in files:
                fail(f"{path.relative_to(ROOT)} names {name}: a record of the C names, use Vec or HashMap")

    core_lib = ((ROOT / "crates/core/src/state.rs" if (ROOT / "crates/core/src/state.rs").exists() else ROOT / "crates/core/src/lib.rs")).read_text()
    base_api_string = ROOT / "crates/base/src/api_string.rs"
    if not base_api_string.is_file() or "pub struct ApiString" not in base_api_string.read_text():
        fail("crates/base/src/api_string.rs must define pub struct ApiString")
    api_obj = (ROOT / "crates/core/src/script/api_object.rs").read_text()
    if "pub use reovim_base::api_string::ApiString;" not in api_obj:
        fail("crates/core/src/script/api_object.rs must re-export ApiString from reovim_base")

    base_array_host = ROOT / "crates/base/src/array_host.rs"
    if base_array_host.is_file():
        ah_src = base_array_host.read_text()
        for token in ("pub struct ArrayHost", "pub static reovim_array_host: ArrayHost"):
            if token in ah_src:
                fail(f"crates/base/src/array_host.rs must not reintroduce dummy host {token}")

    core_garray = ROOT / "crates/core/src/garray.rs"
    if core_garray.is_file():
        gtext = core_garray.read_text()
        if "reovim_base::array_host::" not in gtext or "ArrayHost" not in gtext:
            fail("crates/core/src/garray.rs must re-export ArrayHost from reovim_base")
    elif "pub use reovim_base::garray;" not in core_lib:
        fail("crates/core/src/lib.rs must re-export garray from reovim_base")

    print("base_l0_maps_verify: OK")


if __name__ == "__main__":
    main()
