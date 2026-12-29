//! Compile-time signature checks for split-crate downcalls whose declarations live in
//! `reovim-state` `upcalls_*.rs` and whose definitions live in the sibling crates.
//!
//! `check_upcall_same!` puts the declaration and the definition in one array: two different
//! fn items only unify to a common fn-pointer type when their signatures are identical. An `unsafe fn` unifies with a
//! safe one, so the definition is also given to a safe pointer of its shape.

macro_rules! check_upcall_same {
    ($name:ident, $decl:path, $def:path, $safe:ty) => {
        const _: () = {
            let _ = [$decl, $def];
            let _: $safe = $def;
        };
    };
}

check_upcall_same!(
    reovim_upcall_feat_cmp_add_win_cmd_modifiers,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_add_win_cmd_modifiers,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_add_win_cmd_modifiers,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_allbuf_locked,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_allbuf_locked,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_allbuf_locked,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_cmdline_at_end,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_cmdline_at_end,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_cmdline_at_end,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_cmdline_compl_is_fuzzy,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_cmdline_compl_is_fuzzy,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_cmdline_compl_is_fuzzy,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_cmdline_compl_pattern,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_cmdline_compl_pattern,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_cmdline_compl_pattern,
    fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_cmdline_overstrike,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_cmdline_overstrike,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_cmdline_overstrike,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_cmdline_paste_str,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_cmdline_paste_str,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_cmdline_paste_str,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_cmdline_pum_active,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_cmdline_pum_active,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_cmdline_pum_active,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_cmdline_pum_display,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_cmdline_pum_display,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_cmdline_pum_display,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_cmdline_screen_cleared,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_cmdline_screen_cleared,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_cmdline_screen_cleared,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_cmdline_ui_flush,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_cmdline_ui_flush,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_cmdline_ui_flush,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_cmdpreview_get_bufnr,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_cmdpreview_get_bufnr,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_cmdpreview_get_bufnr,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_cmdpreview_get_ns,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_cmdpreview_get_ns,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_cmdpreview_get_ns,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_compute_cmdrow,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_compute_cmdrow,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_compute_cmdrow,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_curbuf_locked,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_curbuf_locked,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_curbuf_locked,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_expand_command_line,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_expand_command_line,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_expand_command_line,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_expand_generic,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_expand_generic,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_expand_generic,
    fn(_, _, _, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_expand_matches,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_expand_matches,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_expand_matches,
    fn(_, _, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_expand_text,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_expand_text,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_expand_text,
    fn(_, _, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_find_ucmd,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_find_ucmd,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_find_ucmd,
    fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_get_cmdline_firstc,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_get_cmdline_firstc,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_get_cmdline_firstc,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_cmdline_is_active,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_cmdline_is_active,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_cmdline_is_active,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_cmdline_one_key,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_cmdline_one_key,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_cmdline_one_key,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_cmdline_wants_mouse,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_cmdline_wants_mouse,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_cmdline_wants_mouse,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_get_text_locked_msg,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_get_text_locked_msg,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_get_text_locked_msg,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_get_user_input,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_get_user_input,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_get_user_input,
    fn(_, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_getcmdline,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_getcmdline,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_getcmdline,
    extern "C-unwind" fn(_, _, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_enter_command_line,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_enter_command_line,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_enter_command_line,
    fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_getcmdline_prompt,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_getcmdline_prompt,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_getcmdline_prompt,
    fn(_, _, _, _, _, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_ex_prompt_line,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_ex_prompt_line,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_ex_prompt_line,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_gotocmdline,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_gotocmdline,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_gotocmdline,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_putcmdline,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_putcmdline,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_putcmdline,
    extern "C-unwind" fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_redrawcmd,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_redrawcmd,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_redrawcmd,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_redrawcmdline,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_redrawcmdline,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_redrawcmdline,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_script_get,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_script_get,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_script_get,
    fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_set_text_context,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_set_text_context,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_set_text_context,
    fn(_, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_text_locked,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_text_locked,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_text_locked,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_text_locked_msg,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_text_locked_msg,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_text_locked_msg,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_text_or_buf_locked,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_text_or_buf_locked,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_text_or_buf_locked,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_tilde_replace,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_tilde_replace,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_tilde_replace,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_uc_mods,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_uc_mods,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_uc_mods,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_ui_ext_cmdline_block_append,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_ui_ext_cmdline_block_append,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_ui_ext_cmdline_block_append,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_ui_ext_cmdline_block_leave,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_ui_ext_cmdline_block_leave,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_ui_ext_cmdline_block_leave,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_cmp_unputcmdline,
    reovim_state::upcalls_features::reovim_upcall_feat_cmp_unputcmdline,
    reovim_features::upcall_exports::reovim_upcall_feat_cmp_unputcmdline,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_ex_aborted_in_try,
    reovim_state::upcalls_features::reovim_upcall_feat_ex_aborted_in_try,
    reovim_features::reovim_upcall_feat_ex_aborted_in_try,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_ex_aborting,
    reovim_state::upcalls_features::reovim_upcall_feat_ex_aborting,
    reovim_features::reovim_upcall_feat_ex_aborting,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_ex_discard_current_exception,
    reovim_state::upcalls_features::reovim_upcall_feat_ex_discard_current_exception,
    reovim_features::reovim_upcall_feat_ex_discard_current_exception,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_ex_update_force_abort,
    reovim_state::upcalls_features::reovim_upcall_feat_ex_update_force_abort,
    reovim_features::reovim_upcall_feat_ex_update_force_abort,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_fold_has_any_folding,
    reovim_state::upcalls_features::reovim_upcall_feat_fold_has_any_folding,
    reovim_features::reovim_upcall_feat_fold_has_any_folding,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_feat_fold_has_folding,
    reovim_state::upcalls_features::reovim_upcall_feat_fold_has_folding,
    reovim_features::reovim_upcall_feat_fold_has_folding,
    extern "C-unwind" fn(_, _, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_fold_has_folding_win,
    reovim_state::upcalls_features::reovim_upcall_feat_fold_has_folding_win,
    reovim_features::reovim_upcall_feat_fold_has_folding_win,
    extern "C-unwind" fn(_, _, _, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_fold_method_manual,
    reovim_state::upcalls_features::reovim_upcall_feat_fold_method_manual,
    reovim_features::reovim_upcall_feat_fold_method_manual,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_feat_fold_open_cursor,
    reovim_state::upcalls_features::reovim_upcall_feat_fold_open_cursor,
    reovim_features::reovim_upcall_feat_fold_open_cursor,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_fold_update,
    reovim_state::upcalls_features::reovim_upcall_feat_fold_update,
    reovim_features::reovim_upcall_feat_fold_update,
    extern "C-unwind" fn(_, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_prof_add,
    reovim_state::upcalls_features::reovim_upcall_feat_prof_add,
    reovim_features::reovim_upcall_feat_prof_add,
    extern "C-unwind" fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_prof_child_enter,
    reovim_state::upcalls_features::reovim_upcall_feat_prof_child_enter,
    reovim_features::reovim_upcall_feat_prof_child_enter,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_prof_child_exit,
    reovim_state::upcalls_features::reovim_upcall_feat_prof_child_exit,
    reovim_features::reovim_upcall_feat_prof_child_exit,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_feat_prof_end,
    reovim_state::upcalls_features::reovim_upcall_feat_prof_end,
    reovim_features::reovim_upcall_feat_prof_end,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_feat_prof_reset,
    reovim_state::upcalls_features::reovim_upcall_feat_prof_reset,
    reovim_features::reovim_upcall_feat_prof_reset,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_prof_script_line_end,
    reovim_state::upcalls_features::reovim_upcall_feat_prof_script_line_end,
    reovim_features::reovim_upcall_feat_prof_script_line_end,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_prof_script_line_start,
    reovim_state::upcalls_features::reovim_upcall_feat_prof_script_line_start,
    reovim_features::reovim_upcall_feat_prof_script_line_start,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_prof_self,
    reovim_state::upcalls_features::reovim_upcall_feat_prof_self,
    reovim_features::reovim_upcall_feat_prof_self,
    extern "C-unwind" fn(_, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_prof_start,
    reovim_state::upcalls_features::reovim_upcall_feat_prof_start,
    reovim_features::reovim_upcall_feat_prof_start,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_feat_prof_sub_wait,
    reovim_state::upcalls_features::reovim_upcall_feat_prof_sub_wait,
    reovim_features::reovim_upcall_feat_prof_sub_wait,
    extern "C-unwind" fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_prof_time_msg,
    reovim_state::upcalls_features::reovim_upcall_feat_prof_time_msg,
    reovim_features::reovim_upcall_feat_prof_time_msg,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_feat_prof_time_pop,
    reovim_state::upcalls_features::reovim_upcall_feat_prof_time_pop,
    reovim_features::reovim_upcall_feat_prof_time_pop,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_feat_prof_time_push,
    reovim_state::upcalls_features::reovim_upcall_feat_prof_time_push,
    reovim_features::reovim_upcall_feat_prof_time_push,
    extern "C-unwind" fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_l2_buf_has_signs,
    reovim_state::upcalls_l2::reovim_upcall_l2_buf_has_signs,
    reovim_ui::ui::upcall_exports::reovim_upcall_l2_buf_has_signs,
    fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l2_bump_decor_provider_hl_valid,
    reovim_state::upcalls_l2::reovim_upcall_l2_bump_decor_provider_hl_valid,
    reovim_display::upcall_exports::reovim_upcall_l2_bump_decor_provider_hl_valid,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l2_diff_buf_adjust,
    reovim_state::upcalls_l2::reovim_upcall_l2_diff_buf_adjust,
    reovim_display::upcall_exports::reovim_upcall_l2_diff_buf_adjust,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l2_diff_buf_delete,
    reovim_state::upcalls_l2::reovim_upcall_l2_diff_buf_delete,
    reovim_display::upcall_exports::reovim_upcall_l2_diff_buf_delete,
    extern "C-unwind" fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_l2_diff_mode_buf,
    reovim_state::upcalls_l2::reovim_upcall_l2_diff_mode_buf,
    reovim_display::upcall_exports::reovim_upcall_l2_diff_mode_buf,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l2_diffanchors_changed,
    reovim_state::upcalls_l2::reovim_upcall_l2_diffanchors_changed,
    reovim_display::upcall_exports::reovim_upcall_l2_diffanchors_changed,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l2_diffopt_changed,
    reovim_state::upcalls_l2::reovim_upcall_l2_diffopt_changed,
    reovim_display::upcall_exports::reovim_upcall_l2_diffopt_changed,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l2_diffopt_closeoff,
    reovim_state::upcalls_l2::reovim_upcall_l2_diffopt_closeoff,
    reovim_display::upcall_exports::reovim_upcall_l2_diffopt_closeoff,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l2_diffopt_hiddenoff,
    reovim_state::upcalls_l2::reovim_upcall_l2_diffopt_hiddenoff,
    reovim_display::upcall_exports::reovim_upcall_l2_diffopt_hiddenoff,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l2_diffopt_horizontal,
    reovim_state::upcalls_l2::reovim_upcall_l2_diffopt_horizontal,
    reovim_display::upcall_exports::reovim_upcall_l2_diffopt_horizontal,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l2_dump_hl_inspect_stats,
    reovim_state::upcalls_l2::reovim_upcall_l2_dump_hl_inspect_stats,
    reovim_display::upcall_exports::reovim_upcall_l2_dump_hl_inspect_stats,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l2_extmark_clear,
    reovim_state::upcalls_l2::reovim_upcall_l2_extmark_clear,
    reovim_display::upcall_exports::reovim_upcall_l2_extmark_clear,
    extern "C-unwind" fn(_, _, _, _, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_l2_extmark_free_all,
    reovim_state::upcalls_l2::reovim_upcall_l2_extmark_free_all,
    reovim_display::upcall_exports::reovim_upcall_l2_extmark_free_all,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l2_get_buffer_signs,
    reovim_state::upcalls_l2::reovim_upcall_l2_get_buffer_signs,
    reovim_ui::ui::upcall_exports::reovim_upcall_l2_get_buffer_signs,
    fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l2_get_shada_parameter,
    reovim_state::upcalls_l2::reovim_upcall_l2_get_shada_parameter,
    reovim_runtime::runtime_rs::upcall_exports_l8::reovim_upcall_l2_get_shada_parameter,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l2_hl_invalidate_blends,
    reovim_state::upcalls_l2::reovim_upcall_l2_hl_invalidate_blends,
    reovim_display::upcall_exports::reovim_upcall_l2_hl_invalidate_blends,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l2_ns_link_group,
    reovim_state::upcalls_l2::reovim_upcall_l2_ns_link_group,
    reovim_display::upcall_exports::reovim_upcall_l2_ns_link_group,
    extern "C-unwind" fn(_, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_l2_shada_write_file,
    reovim_state::upcalls_l2::reovim_upcall_l2_shada_write_file,
    reovim_runtime::runtime_rs::upcall_exports_l8::reovim_upcall_l2_shada_write_file,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_l2_sign_set_context_in_sign_cmd,
    reovim_state::upcalls_l2::reovim_upcall_l2_sign_set_context_in_sign_cmd,
    reovim_ui::ui::upcall_exports::reovim_upcall_l2_sign_set_context_in_sign_cmd,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_l3_match_clear_matches,
    reovim_state::upcalls_l3::reovim_upcall_l3_match_clear_matches,
    reovim_ui::ui::upcall_exports::reovim_upcall_l3_match_clear_matches,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l3_reset_expand_highlight,
    reovim_state::upcalls_l3::reovim_upcall_l3_reset_expand_highlight,
    reovim_ui::ui::upcall_exports::reovim_upcall_l3_reset_expand_highlight,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l3_reset_synblock,
    reovim_state::upcalls_l3::reovim_upcall_l3_reset_synblock,
    reovim_ui::ui::upcall_exports::reovim_upcall_l3_reset_synblock,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_cause_errthrow,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_cause_errthrow,
    reovim_features::reovim_upcall_l4e_cause_errthrow,
    fn(_, _, _, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_check_opt_wim,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_check_opt_wim,
    reovim_features::upcall_exports::reovim_upcall_l4e_check_opt_wim,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l4e_cmdline_last_prompt_id,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_cmdline_last_prompt_id,
    reovim_features::upcall_exports::reovim_upcall_l4e_cmdline_last_prompt_id,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l4e_compl_use_pum,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_compl_use_pum,
    reovim_features::upcall_exports::reovim_upcall_l4e_compl_use_pum,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_do_in_runtimepath,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_do_in_runtimepath,
    reovim_runtime::upcall_exports::reovim_upcall_l4e_do_in_runtimepath,
    fn(_, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_with_cleanup,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_with_cleanup,
    reovim_features::reovim_upcall_l4e_with_cleanup,
    fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_expand_packadd_dir,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_expand_packadd_dir,
    reovim_runtime::upcall_exports::reovim_upcall_l4e_expand_packadd_dir,
    fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_expand_rt_dir,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_expand_rt_dir,
    reovim_runtime::upcall_exports::reovim_upcall_l4e_expand_rt_dir,
    fn(_, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_expand_runtime_cmd,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_expand_runtime_cmd,
    reovim_runtime::upcall_exports::reovim_upcall_l4e_expand_runtime_cmd,
    fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_globpath,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_globpath,
    reovim_features::upcall_exports::reovim_upcall_l4e_globpath,
    fn(_, _, _, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_list_version,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_list_version,
    reovim_eval::upcall_exports::reovim_upcall_l4e_list_version,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l4e_load_plugins,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_load_plugins,
    reovim_runtime::upcall_exports::reovim_upcall_l4e_load_plugins,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l4e_min_vim_version,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_min_vim_version,
    reovim_eval::upcall_exports::reovim_upcall_l4e_min_vim_version,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l4e_profile_dump,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_profile_dump,
    reovim_features::reovim_upcall_l4e_profile_dump,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l4e_profile_passed_limit,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_profile_passed_limit,
    reovim_features::reovim_upcall_l4e_profile_passed_limit,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_profile_setlimit,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_profile_setlimit,
    reovim_features::reovim_upcall_l4e_profile_setlimit,
    extern "C-unwind" fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_runtime_init,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_runtime_init,
    reovim_runtime::upcall_exports::reovim_upcall_l4e_runtime_init,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l4e_runtimepath_default,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_runtimepath_default,
    reovim_runtime::upcall_exports::reovim_upcall_l4e_runtimepath_default,
    fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_set_ctx_runtime_cmd,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_set_ctx_runtime_cmd,
    reovim_runtime::upcall_exports::reovim_upcall_l4e_set_ctx_runtime_cmd,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_should_abort,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_should_abort,
    reovim_features::reovim_upcall_l4e_should_abort,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_time_finish,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_time_finish,
    reovim_features::reovim_upcall_l4e_time_finish,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_l4e_time_init,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_time_init,
    reovim_features::reovim_upcall_l4e_time_init,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_time_start,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_time_start,
    reovim_features::reovim_upcall_l4e_time_start,
    fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_uc_clear,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_uc_clear,
    reovim_features::upcall_exports::reovim_upcall_l4e_uc_clear,
    fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_l4e_ui_ext_cmdline_hide,
    reovim_state::upcalls_l4_eval::reovim_upcall_l4e_ui_ext_cmdline_hide,
    reovim_features::upcall_exports::reovim_upcall_l4e_ui_ext_cmdline_hide,
    extern "C-unwind" fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_rt_autoload_name,
    reovim_state::upcalls_runtime::reovim_upcall_rt_autoload_name,
    reovim_runtime::upcall_exports::reovim_upcall_rt_autoload_name,
    fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_rt_visit_directories,
    reovim_state::upcalls_runtime::reovim_upcall_rt_visit_directories,
    reovim_runtime::upcall_exports::reovim_upcall_rt_visit_directories,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_rt_do_source,
    reovim_state::upcalls_runtime::reovim_upcall_rt_do_source,
    reovim_runtime::upcall_exports::reovim_upcall_rt_do_source,
    fn(_, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_rt_do_source_str,
    reovim_state::upcalls_runtime::reovim_upcall_rt_do_source_str,
    reovim_runtime::upcall_exports::reovim_upcall_rt_do_source_str,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_rt_estack_sfile,
    reovim_state::upcalls_runtime::reovim_upcall_rt_estack_sfile,
    reovim_runtime::upcall_exports::reovim_upcall_rt_estack_sfile,
    fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_rt_free_autoload_scriptnames,
    reovim_state::upcalls_runtime::reovim_upcall_rt_free_autoload_scriptnames,
    reovim_runtime::upcall_exports::reovim_upcall_rt_free_autoload_scriptnames,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_rt_get_lib_dir,
    reovim_state::upcalls_runtime::reovim_upcall_rt_get_lib_dir,
    reovim_runtime::upcall_exports::reovim_upcall_rt_get_lib_dir,
    fn() -> _
);
check_upcall_same!(
    reovim_upcall_rt_rtp_generation,
    reovim_state::upcalls_runtime::reovim_upcall_rt_rtp_generation,
    reovim_runtime::upcall_exports::reovim_upcall_rt_rtp_generation,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_rt_runtime_get_named,
    reovim_state::upcalls_runtime::reovim_upcall_rt_runtime_get_named,
    reovim_runtime::upcall_exports::reovim_upcall_rt_runtime_get_named,
    fn(_, _, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_rt_runtime_get_named_thread,
    reovim_state::upcalls_runtime::reovim_upcall_rt_runtime_get_named_thread,
    reovim_runtime::upcall_exports::reovim_upcall_rt_runtime_get_named_thread,
    fn(_, _, _, _) -> _
);
check_upcall_same!(
    reovim_upcall_rt_runtime_inspect,
    reovim_state::upcalls_runtime::reovim_upcall_rt_runtime_inspect,
    reovim_runtime::upcall_exports::reovim_upcall_rt_runtime_inspect,
    fn(_) -> _
);
check_upcall_same!(
    reovim_upcall_rt_script_autoload,
    reovim_state::upcalls_runtime::reovim_upcall_rt_script_autoload,
    reovim_runtime::upcall_exports::reovim_upcall_rt_script_autoload,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_rt_search_path_validate,
    reovim_state::upcalls_runtime::reovim_upcall_rt_search_path_validate,
    reovim_runtime::upcall_exports::reovim_upcall_rt_search_path_validate,
    extern "C-unwind" fn() -> _
);
check_upcall_same!(
    reovim_upcall_rt_source_runtime,
    reovim_state::upcalls_runtime::reovim_upcall_rt_source_runtime,
    reovim_runtime::upcall_exports::reovim_upcall_rt_source_runtime,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_rt_source_runtime_vim_lua,
    reovim_state::upcalls_runtime::reovim_upcall_rt_source_runtime_vim_lua,
    reovim_runtime::upcall_exports::reovim_upcall_rt_source_runtime_vim_lua,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_rt_stacktrace_create,
    reovim_state::upcalls_runtime::reovim_upcall_rt_stacktrace_create,
    reovim_runtime::upcall_exports::reovim_upcall_rt_stacktrace_create,
    fn() -> _
);
check_upcall_same!(
    reovim_upcall_rt_do_finish,
    reovim_state::upcalls_runtime::reovim_upcall_rt_do_finish,
    reovim_runtime::upcall_exports::reovim_upcall_rt_do_finish,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_rt_cmd_source_buffer,
    reovim_state::upcalls_runtime::reovim_upcall_rt_cmd_source_buffer,
    reovim_runtime::upcall_exports::reovim_upcall_rt_cmd_source_buffer,
    fn(_, _) -> _
);
check_upcall_same!(
    reovim_upcall_core_install_completion_names,
    reovim_state::upcalls_features::reovim_upcall_core_install_completion_names,
    crate::completion_names::reovim_upcall_core_install_completion_names,
    fn() -> _
);
check_upcall_same!(
    reovim_upcall_core_install_commands,
    reovim_state::upcalls_features::reovim_upcall_core_install_commands,
    crate::outer_commands::reovim_upcall_core_install_commands,
    fn() -> _
);
