//! Completion state access and ownership compose the Rust completion controller.
use super::*;

pub fn reovim_compl_dir_forward() -> bool {
    compl_state(|s| s.direction.get() == 1)
}
pub fn reovim_compl_shows_dir_backward() -> bool {
    compl_state(|s| s.shown_direction.get() == -1)
}
pub fn reovim_compl_shows_dir_forward() -> bool {
    compl_state(|s| s.shown_direction.get() == 1)
}
pub fn reovim_compl_status_adding() -> bool {
    compl_state(|s| s.continuation.get() & 1 != 0)
}
pub fn reovim_compl_status_sol() -> bool {
    compl_state(|s| s.continuation.get() & 16 != 0)
}
pub fn reovim_cot_fuzzy() -> bool {
    fuzzy()
}
pub fn reovim_ins_compl_active() -> bool {
    compl_state(|s| s.started.get())
}
pub fn reovim_ins_compl_cancel() -> bool {
    reovim_ins_compl_stop(32, compl_state(|s| s.mode.get()), true)
}
pub fn reovim_ins_compl_enter_selects() -> bool {
    compl_state(|s| s.enter_selects.get())
}
pub fn reovim_ins_compl_has_shown_match() -> bool {
    shown_match().is_none_or(|shown| shown.next() != Some(shown))
}
pub fn reovim_ins_compl_interrupted() -> bool {
    compl_state(|s| s.completion_interrupted.get() || s.time_expired.get())
}
pub fn reovim_ins_compl_is_match_selected() -> bool {
    shown_match().is_some() && shown_match() != first_match()
}
pub fn reovim_ins_compl_long_shown_match() -> bool {
    shown_match().is_some_and(|shown| {
        let column = compl_state(|s| s.column.get());
        shown.get().text.is_some()
            && shown.with_text(<[u8]>::len) as i32
                > reovim_base::window_cursor::cursor().col - column
    })
}
pub fn reovim_ins_compl_preinsert_effect() -> bool {
    preinsert_effect()
}
pub fn reovim_ins_compl_preinsert_longest() -> bool {
    preinsert_longest()
}
pub fn reovim_ins_compl_used_match() -> bool {
    compl_state(|s| s.used_match.get())
}
pub fn reovim_is_nearest_active() -> bool {
    (compl_state(|s| s.autocomplete.get()) || completion_flags() & host::nearest() != 0) && !fuzzy()
}
pub fn reovim_ctrl_x_mode_cmdline() -> bool {
    matches!(compl_state(|s| s.mode.get()), 11 | 17)
}
pub fn reovim_ctrl_x_mode_dictionary() -> bool {
    compl_state(|s| s.mode.get() == 265)
}
pub fn reovim_ctrl_x_mode_eval() -> bool {
    compl_state(|s| s.mode.get() == 16)
}
pub fn reovim_ctrl_x_mode_files() -> bool {
    compl_state(|s| s.mode.get() == 4)
}
pub fn reovim_ctrl_x_mode_function() -> bool {
    compl_state(|s| s.mode.get() == 12)
}
pub fn reovim_ctrl_x_mode_line_or_eval() -> bool {
    matches!(compl_state(|s| s.mode.get()), 3 | 16)
}
pub fn reovim_ctrl_x_mode_none() -> bool {
    compl_state(|s| s.mode.get() == 0)
}
pub fn reovim_ctrl_x_mode_normal() -> bool {
    compl_state(|s| s.mode.get() == 0)
}
pub fn reovim_ctrl_x_mode_not_defined_yet() -> bool {
    compl_state(|s| s.mode.get() == 1)
}
pub fn reovim_ctrl_x_mode_omni() -> bool {
    compl_state(|s| s.mode.get() == 13)
}
pub fn reovim_ctrl_x_mode_path_defines() -> bool {
    compl_state(|s| s.mode.get() == 263)
}
pub fn reovim_ctrl_x_mode_path_patterns() -> bool {
    compl_state(|s| s.mode.get() == 262)
}
pub fn reovim_ctrl_x_mode_register() -> bool {
    compl_state(|s| s.mode.get() == 19)
}
pub fn reovim_ctrl_x_mode_scroll() -> bool {
    compl_state(|s| s.mode.get() == 2)
}
pub fn reovim_ctrl_x_mode_spell() -> bool {
    compl_state(|s| s.mode.get() == 14)
}
pub fn reovim_ctrl_x_mode_tags() -> bool {
    compl_state(|s| s.mode.get() == 261)
}
pub fn reovim_ctrl_x_mode_thesaurus() -> bool {
    compl_state(|s| s.mode.get() == 266)
}
pub fn reovim_ctrl_x_mode_whole_line() -> bool {
    compl_state(|s| s.mode.get() == 3)
}
pub fn reovim_compl_status_clear() {
    compl_state(|s| s.continuation.set(0));
}
pub fn reovim_ins_compl_enable_autocomplete() {
    compl_state(|s| {
        s.autocomplete.set(true);
        s.get_longest.set(false);
    });
}
pub fn reovim_ins_compl_init_get_longest() {
    compl_state(|s| s.get_longest.set(false));
}
pub fn reovim_get_compl_len() -> i32 {
    completion_length()
}
pub fn reovim_get_cot_flags() -> u32 {
    completion_flags()
}
pub fn reovim_ins_compl_col() -> i32 {
    compl_state(|s| s.column.get())
}
pub fn reovim_ins_compl_len() -> i32 {
    compl_state(|s| s.length.get())
}
/// The leader, or else the text that the completion started with.
pub fn reovim_ins_compl_leader() -> Option<Rc<CStr>> {
    leader_text().0
}
pub fn reovim_ins_compl_leader_len() -> usize {
    leader_text().len()
}
pub fn reovim_ins_compl_pum_key(c: i32) -> bool {
    host::popup_visible() && host::navigation_keys().contains(&c)
}
/// Whether completion runs in `window`, which still shows the buffer that it started in.
pub fn reovim_ins_compl_win_active(window: LiveWindow<'_>) -> bool {
    compl_state(|s| s.is_active_in(window.raw(), window.buffer().map(LiveBuffer::raw)))
}
pub fn reovim_thesaurus_func_complete(kind: i32) -> bool {
    kind == 266
        && (!local_function_bytes(curbuf().raw(), 2).is_empty()
            || reovim_base::option_values::THESAURUSFUNC.first_byte() != 0)
}
pub fn reovim_save_orig_extmarks() {
    let row = reovim_base::window_cursor::cursor().line - 1;
    let (col, length) = compl_state(|s| (s.column.get(), s.length.get()));
    let marks = host::extmarks_in(curbuf().raw(), row, col, col + length);
    compl_state(|s| s.append_orig_extmarks(marks));
}
pub fn reovim_restore_orig_extmarks() {
    let marks = compl_state(CompleteRuntimeState::snapshot_orig_extmarks);
    for info in marks.into_iter().rev() {
        host::apply_extmark(info);
    }
}
pub fn reovim_get_next_include_file_completion(kind: i32) {
    let (continuation, direction, silent) = compl_state(|s| {
        (
            s.continuation.get(),
            s.direction.get(),
            s.autocomplete.get(),
        )
    });
    let search_kind = if kind == 263 && continuation & 16 == 0 {
        host::find_define()
    } else {
        host::find_any()
    };
    host::include_search(&compl_pattern(), direction, search_kind, silent);
}
