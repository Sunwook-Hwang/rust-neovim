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
export_c!(safe reovim_ins_compl_has_shown_match,()->bool,h,{compl_shown_match().is_null()||compl_shown_match()!=(*compl_shown_match()).next});
pub fn reovim_ins_compl_interrupted() -> bool {
    compl_state(|s| s.completion_interrupted.get() || s.time_expired.get())
}
pub fn reovim_ins_compl_is_match_selected() -> bool {
    !compl_shown_match().is_null() && compl_shown_match() != compl_first_match()
}
export_c!(safe reovim_ins_compl_long_shown_match,()->bool,h,{!compl_shown_match().is_null()&&!((*compl_shown_match()).text.data).is_null()&&((*compl_shown_match()).text.size as i32)>(*completion_cursor()).col-compl_state(|s| s.column.get())});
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
pub fn reovim_ins_compl_leader() -> *mut u8 {
    leader_text().data
}
pub fn reovim_ins_compl_leader_len() -> usize {
    leader_text().size
}
export_c!(reovim_cp_get_next,(node:*mut c_void)->*mut c_void,h,{(*node.cast::<Match>()).next.cast()});
export_c!(reovim_cp_set_next,(node:*mut c_void,next:*mut c_void)->(),h,{(*node.cast::<Match>()).next=next.cast()});
export_c!(reovim_cp_get_prev,(node:*mut c_void)->*mut c_void,h,{(*node.cast::<Match>()).previous.cast()});
export_c!(reovim_cp_set_prev,(node:*mut c_void,prev:*mut c_void)->(),h,{(*node.cast::<Match>()).previous=prev.cast()});
export_c!(safe reovim_ins_compl_pum_key,(c:i32)->bool,h,{host::popup_visible()&&host::navigation_keys().contains(&c)});
pub fn reovim_is_first_match(match_ptr: *const Match) -> bool {
    match_ptr == compl_first_match()
}
export_c!(reovim_match_at_original_text,(match_ptr:*const Match)->bool,h,{(*match_ptr).flags&1!=0});
export_c!(reovim_ins_compl_win_active,(window:*mut c_void)->bool,h,{compl_state(|s| s.started.get() && window == s.curr_win.get() && field::<*mut c_void>(window,host::window_scan_offsets()[1]) == s.curr_buf.get())});
export_c!(reovim_f_complete_add,(args:*mut Value,result:*mut Value)->(),h,{(*result).data.number=reovim_ins_compl_add_tv(args,0,false) as i64});
export_c!(reovim_f_preinserted,(result:*mut Value)->(),h,{if preinsert_effect(){(*result).data.number=1;}});
export_c!(safe reovim_thesaurus_func_complete,(kind:i32)->bool,h,{kind==266&&(*local_function(reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buffer()),2)!=0||reovim_base::option_values::THESAURUSFUNC.first_byte()!=0)});
export_c!(safe reovim_free_insexpand_stuff,()->(),h,{crate::input::free((*host::original()).data.cast());*host::original()=ApiString{data:ptr::null_mut(),size:0};clear_extmarks();for callback in host::global_callbacks(){crate::value::expression::callback_release(&mut *callback);}clear_cached_cpt_callbacks();});
export_c!(safe reovim_save_orig_extmarks,()->(),h,{
    let row=(*completion_cursor()).line-1;
    let col=compl_state(|s| s.column.get());
    let mut raw = crate::storage::updates::Vector::<crate::storage::undo::codec::Extmark> {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    };
    host::splice_extmarks(reovim_state::typed_refs::BufferRef::from_raw_unchecked(*host::current_buffer()),row,col,col+compl_state(|s| s.length.get()),&mut raw);
    if raw.size > 0 && !raw.items.is_null() {
        let marks = core::slice::from_raw_parts(raw.items, raw.size);
        compl_state(|s| s.append_orig_extmarks(marks));
    }
    crate::allocation::xfree(raw.items.cast());
});
export_c!(safe reovim_restore_orig_extmarks,()->(),h,{
    let marks = compl_state(CompleteRuntimeState::snapshot_orig_extmarks);
    for info in marks.iter().rev() {
        host::apply_extmark(info);
    }
});
export_c!(safe reovim_get_next_include_file_completion,(kind:i32)->(),h,{let search_kind=if kind==263&&compl_state(|s| s.continuation.get())&16==0{host::find_define()}else{host::find_any()};let pat=compl_pattern();let pat_slice = if pat.data.is_null() { &[] } else { core::slice::from_raw_parts(pat.data, pat.size) };host::include_search(pat_slice,compl_state(|s| s.direction.get()),search_kind,compl_state(|s| s.autocomplete.get()));});
