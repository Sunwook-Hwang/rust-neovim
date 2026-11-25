//! Centralized `utf8proc` external C bindings.

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C" {
    pub(crate) fn utf8proc_grapheme_break(c1: i32, c2: i32) -> bool;
    pub(crate) fn utf8proc_grapheme_break_stateful(c1: i32, c2: i32, state: *mut i32) -> bool;
}
