//! Centralized `utf8proc` external C bindings.

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C" {
    pub(crate) fn utf8proc_category(c: i32) -> i32;
    pub(crate) fn utf8proc_decompose_char(
        codepoint: i32,
        dst: *mut i32,
        bufsize: isize,
        options: i32,
        last_boundclass: *mut i32,
    ) -> isize;
    pub(crate) fn utf8proc_get_property(c: i32) -> *const u8;
    pub(crate) fn utf8proc_grapheme_break(c1: i32, c2: i32) -> bool;
    pub(crate) fn utf8proc_grapheme_break_stateful(c1: i32, c2: i32, state: *mut i32) -> bool;
    pub(crate) fn utf8proc_tolower(c: i32) -> i32;
    pub(crate) fn utf8proc_toupper(c: i32) -> i32;
}
