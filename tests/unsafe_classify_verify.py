#!/usr/bin/env python3
# mode: no-binary (rules of scripts/unsafe_classify.py)
"""Check the rules of scripts/unsafe_classify.py on small snippets, and that its totals are the ratchet guard's.

It does not ask that docs/unsafe-classification.md is current: that is regenerated once per gate batch.
"""
from __future__ import annotations

import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import unsafe_classify as uc  # noqa: E402

SNIPPET = """
unsafe extern "C" { fn uv_run(l: *mut c_void) -> i32; fn reovim_link(n: i32); fn strlen(s: *const u8) -> usize; }
unsafe fn helper(n: i32) {}
struct Holder { items: *mut GArray }
#[unsafe(no_mangle)]
pub extern "C" fn plugin_symbol(p: *mut Exarg) { unsafe { (*p).x = 1 } }
#[unsafe(no_mangle)]
pub extern "C" fn reovim_hidden(p: *mut Exarg) { unsafe { (*p).x = 1 } }
unsafe extern "C" fn from_lua(state: *mut lua_State) -> i32 { unsafe { helper(1) }; 0 }
fn foreign(l: *mut c_void) { unsafe { uv_run(l) }; }
fn offset(w: Win) { unsafe { w.ptr().byte_add(8).cast::<i32>().read() }; }
fn constant(w: Win) { unsafe { w.read(win::HEIGHT) }; }
fn value(tv: *mut Value) { unsafe { (*tv).kind = 1 } }
fn container(h: &Holder) { unsafe { (*h.items).len = 0 } }
fn text(p: *const u8) { unsafe { CStr::from_ptr(p.cast()) }; }
fn walk(p: *const u8) { unsafe { while *p.add(1) != 0 {} } }
fn length(p: *const u8) { unsafe { strlen(p) }; }
fn global() { unsafe { *globals_retired::p_ru.get() }; }
fn typed(w: *mut c_void) { unsafe { LiveWindow::from_raw(w) }; }
fn borrow(e: *mut Exarg) { unsafe { &mut *e }; }
fn cast(e: *mut c_void) { unsafe { (*e.cast::<Exarg>()).x }; }
fn call() { unsafe { helper(2) } }
fn link() { unsafe { reovim_link(2) } }
fn nothing() { unsafe { $body } }
fn both(tv: *mut Value) { unsafe { (*tv).kind = 1; helper(1); uv_run(tv.cast()) }; }
"""
WANT = {
    "plugin_symbol": "ffi_export", "reovim_hidden": "raw_struct", "from_lua": "ffi_external", "foreign": "ffi_external",
    "offset": "entity_offset", "constant": "entity_offset", "value": "typval", "container": "raw_collection",
    "text": "raw_text", "walk": "raw_text", "length": "raw_text", "global": "global_cell", "typed": "entity_ref",
    "borrow": "raw_struct", "cast": "raw_struct", "call": "internal_call", "link": "internal_call", "nothing": "other",
    "both": "ffi_external",
}


def check_rules() -> None:
    source = uc.Source("crates/demo/src/lib.rs", "demo", SNIPPET)
    work, got = uc.Workspace([source]), {}
    for pos in uc.block_positions(SNIPPET):
        opened, fn = SNIPPET.index("{", pos), source.enclosing(pos)
        got[fn.name] = work.classify(source, source.code[opened + 1:uc.guard.item_end(source.code, opened) - 1], fn)
    wrong = {n: got[n]["primary"] for n in WANT if got[n]["primary"] != WANT[n]}
    assert not wrong and got.keys() == WANT.keys(), wrong or got.keys() ^ WANT.keys()
    assert got["both"]["classes"] == ["ffi_external", "typval"], got["both"]
    assert got["both"]["callees"] == ["helper"] and got["both"]["external"] == ["uv_run"], got["both"]
    assert got["link"]["callees"] == ["reovim_link"], got["link"]


def check_report() -> None:
    """The whole script on a two-file workspace. Comparing the real one with the guard is part of `--report`."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "crates/demo/src").mkdir(parents=True)
        (root / "crates/demo/src/lib.rs").write_text("mod walk;\n" + SNIPPET)
        (root / "crates/demo/src/walk.rs").write_text("pub fn first(p: *const u8) -> u8 { unsafe { *p } }\n")
        items = uc.scan(root)
        uc.check_totals(root, items)
        counted = uc.totals(uc.report(root, items))
        assert counted["total"] == len(WANT) + 1 and counted["raw_text"] == 4, counted
        assert len(uc.summary({}, counted, items).splitlines()) <= 10


if __name__ == "__main__":
    check_rules()
    check_report()
    print("PASS unsafe_classify_verify")
