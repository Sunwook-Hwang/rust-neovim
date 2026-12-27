//! Execution frontends share canonical regex state and allocation owners.
pub fn reovim_regex_free_scratch() {
    super::cache::drain_unreferenced();
    super::regstack_clear();
    super::backpos_clear();
    super::clear_line_copy_buf();
    super::clear_previous_sub();
}
pub fn reovim_regex_cpo_flags() {
    super::reg_cpo_lit_set(i32::from(super::cpo_literal()));
}
pub fn reovim_regex_word(character: i32) -> bool {
    super::reovim_regex_is_word_buf(character, super::rex_get().buf)
}
