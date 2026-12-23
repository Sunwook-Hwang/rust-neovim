//! Link-time downcalls into the parallel sibling crate `reovim-features` (`R1b`).
//!
//! Compile-time signature verification lives in `crates/core/src/upcall_checks_features.rs`.

#![allow(dead_code, improper_ctypes)]

#[cfg(windows)]
use crate::allocation::Arena;
#[cfg(windows)]
use crate::script::api_object::ApiDict;
use core::ffi::c_void;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_tag_free_tagfunc_option();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_tag_set_ref_in_tagfunc(copy_id: i32) -> bool;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_tag_set_buflocal_tfu_callback(buf: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_tag_do_tag(
        tag: *mut u8,
        kind: i32,
        count: i32,
        forceit: i32,
        verbose: bool,
    );
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_tag_freematch();
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_tag_find_tags(
        pat: *mut u8,
        num_matches: *mut i32,
        matchesp: *mut *mut *mut u8,
        flags: i32,
        mincount: i32,
        buf_ffname: *mut u8,
    ) -> i32;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_tag_get_tagfname(tnp: *mut c_void, first: i32, buf: *mut u8) -> i32;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_tag_tagname_free(tnp: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_tag_tagstack_clear_entry(item: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_tag_expand_tags(
        tagnames: bool,
        pat: *mut u8,
        num_file: *mut i32,
        file: *mut *mut *mut u8,
    ) -> i32;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_tag_get_tags(
        list: *mut crate::value::List,
        pat: *mut u8,
        buf_fname: *mut u8,
    ) -> i32;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_tag_get_tagstack(wp: *mut c_void, retdict: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_tag_set_tagstack(
        wp: *mut c_void,
        dict: *const c_void,
        action: i32,
    ) -> i32;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_tag_do_tags(eap: *mut c_void);

    // --- F2: quickfix ---
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_ex_cbelow(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_ex_cbottom(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_ex_cbuffer(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_ex_cc(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_ex_cclose(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_ex_cexpr(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_ex_cfile(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_ex_cnext(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_ex_copen(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_ex_cwindow(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_ex_helpgrep(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_ex_make(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_ex_vimgrep(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_qf_age(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_qf_history(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_qf_list(eap: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_current_entry(wp: *mut c_void) -> i32;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_qf_set_ref_in_quickfix(copy_id: i32) -> bool;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_init(
        wp: *mut c_void,
        efile: *const u8,
        errorformat: *mut u8,
        newlist: i32,
        qf_title: *const u8,
        enc: *mut u8,
    ) -> i32;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_qf_resize_stack(n: i32);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_ll_resize_stack(wp: *mut c_void, n: i32);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_jump(qi: *mut c_void, dir: i32, errornr: i32, forceit: i32);
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_qf_stack_get_bufnr() -> i32;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_copy_loclist_stack(from: *mut c_void, to: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_free_all(wp: *mut c_void);
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_qf_view_result(split: bool);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_get_cur_idx(eap: *mut c_void) -> usize;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_get_cur_valid_idx(eap: *mut c_void) -> i32;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_get_valid_size(eap: *mut c_void) -> usize;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_get_size(eap: *mut c_void) -> usize;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_qf_grep_internal(cmdidx: i32) -> i32;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_qf_init_stack();
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_qf_mark_adjust(
        buf: *mut c_void,
        wp: *mut c_void,
        line1: i32,
        line2: i32,
        amount: i32,
        amount_after: i32,
    ) -> bool;

    // --- F5: completion ---
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_escape_text(text: *const u8, chars: *const u8) -> *mut u8;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_cmdline_fuzzy_complete(text: *const u8) -> bool;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_vim_strsave_fnameescape(
        filename: *const u8,
        kind: i32,
    ) -> *mut u8;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_tilde_replace(
        pattern: *const u8,
        count: i32,
        files: *mut *mut u8,
    );
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_text_locked() -> bool;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_curbuf_locked() -> bool;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_allbuf_locked() -> bool;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_text_or_buf_locked() -> bool;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_text_locked_msg();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_get_text_locked_msg() -> *const u8;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_compute_cmdrow();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_gotocmdline(clear: bool);
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_redrawcmd();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_redrawcmdline();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_cmdline_ui_flush();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_cmdline_screen_cleared();
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_cmdline_paste_str(text: *const u8, literally: bool);
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_cmdline_pum_display(changed: bool);
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_cmdline_pum_active() -> bool;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_set_cmd_context(
        xp: *mut c_void,
        text: *mut u8,
        length: i32,
        column: i32,
        use_line: i32,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_expand_cmdline(
        xp: *mut c_void,
        text: *const u8,
        column: i32,
        count: *mut i32,
        matches: *mut *mut *mut u8,
    ) -> i32;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_addstar(
        filename: *mut u8,
        length: usize,
        current: i32,
    ) -> *mut u8;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_get_list_range(
        text: *mut *mut u8,
        first: *mut i32,
        last: *mut i32,
    ) -> i32;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_putcmdline(character: i8, shift: bool);
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_unputcmdline();
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_script_get(command: *mut c_void, length: *mut usize) -> *mut u8;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_getcmdline(
        firstc: i32,
        count: i32,
        indent: i32,
        do_concat: bool,
    ) -> *mut u8;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_getcmdline_prompt(
        firstc: i32,
        prompt: *const u8,
        hl_id: i32,
        xp_context: i32,
        xp_arg: *const u8,
        cb: crate::value::Callback,
        one_key: bool,
        mouse_used: *mut bool,
    ) -> *mut u8;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_getexline(
        c: i32,
        cookie: *mut c_void,
        indent: i32,
        do_concat: bool,
    ) -> *mut u8;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_get_user_input(
        argvars: *const crate::value::Value,
        rettv: *mut crate::value::Value,
        inputdialog: bool,
        secret: bool,
    );
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_cmdpreview_get_bufnr() -> i32;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_cmdpreview_get_ns() -> i32;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_ui_ext_cmdline_block_append(indent: usize, line: *const u8);
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_ui_ext_cmdline_block_leave();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_cmdline_overstrike() -> bool;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_cmdline_at_end() -> bool;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_get_cmdline_firstc() -> i32;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_get_cmdline_info() -> *mut c_void;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_cmdline_compl_pattern() -> *mut u8;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_cmdline_compl_is_fuzzy() -> bool;
    #[cfg(not(test))]
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_expand_init(xp: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_expand_one(
        xp: *mut c_void,
        str: *mut u8,
        orig: *mut u8,
        options: i32,
        mode: i32,
    ) -> *mut u8;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_expand_cleanup(xp: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_expand_generic(
        pat: *const u8,
        xp: *mut c_void,
        regmatch: *mut c_void,
        matches: *mut *mut *mut u8,
        num_matches: *mut i32,
        func: crate::options::OptionGetter,
        insensitive: bool,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_add_win_cmd_modifiers(
        buf: *mut u8,
        cmod: *const c_void,
        multi_mods: *mut bool,
    ) -> usize;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_cmdcomplete_str_to_type(s: *const u8) -> i32;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_cmdcomplete_type_to_str(
        expand: i32,
        compl_arg: *const u8,
    ) -> *mut u8;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_do_ucmd(eap: *mut c_void, preview: bool) -> i32;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_find_ucmd(
        eap: *mut c_void,
        p: *mut u8,
        full: *mut i32,
        xp: *mut c_void,
        complp: *mut i32,
    ) -> *mut u8;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_parse_compl_arg(
        value: *const u8,
        vallen: i32,
        complp: *mut i32,
        argt: *mut u32,
        compl_arg: *mut *mut u8,
    ) -> i32;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_set_context_in_user_cmd(
        xp: *mut c_void,
        arg: *const u8,
    ) -> *const u8;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_set_context_in_user_cmdarg(
        cmd: *const u8,
        arg: *const u8,
        argt: u32,
        context: i32,
        xp: *mut c_void,
        forceit: bool,
    ) -> *const u8;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_uc_mods(buf: *mut u8, cmod: *const c_void, quote: bool) -> usize;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_f_getcmdcomplpat(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_f_getcmdcompltype(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_f_getcmdline(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_f_getcmdpos(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_f_getcmdprompt(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_f_getcmdscreenpos(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_f_getcmdtype(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_f_setcmdline(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_f_setcmdpos(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_f_wildtrigger(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_f_cmdcomplete_info(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_f_getcompletion(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_f_getcompletiontype(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_did_set_cedit(args: *mut c_void) -> *const u8;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_expand_user_command_name(index: i32) -> *mut u8;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_get_user_command_name(index: i32, kind: i32) -> *mut u8;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_free_ucmd(command: *mut c_void);
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_uc_add_command(
        name: *const u8,
        name_length: usize,
        replacement: *const u8,
        flags: u32,
        default: i64,
        local_flags: i32,
        completion: i32,
        completion_argument: *mut u8,
        completion_reference: i32,
        preview_reference: i32,
        address: i32,
        lua_reference: i32,
        native_reference: i32,
        force: bool,
    ) -> i32;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_parse_addr_type_arg(
        value: *mut u8,
        length: i32,
        address: *mut i32,
    ) -> i32;
    #[cfg(not(test))]
    pub fn reovim_upcall_feat_cmp_commands_array(
        buffer: *mut c_void,
        arena: *mut c_void,
    ) -> crate::script::api_object::ApiDict;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_feat_cmp_ucmds_ptr() -> *mut crate::garray::GArray;
    pub fn reovim_upcall_feat_fold_has_any_folding(win: *mut core::ffi::c_void) -> i32;
    pub fn reovim_upcall_feat_fold_has_folding(
        win: *mut core::ffi::c_void,
        line: i32,
        first: *mut i32,
        last: *mut i32,
    ) -> bool;
    pub fn reovim_upcall_feat_fold_has_folding_win(
        win: *mut core::ffi::c_void,
        line: i32,
        first: *mut i32,
        last: *mut i32,
        cache: bool,
        info: *mut core::ffi::c_void,
    ) -> bool;
    pub fn reovim_upcall_feat_fold_find_wl_entry(win: *mut core::ffi::c_void, line: i32) -> i32;
    pub fn reovim_upcall_feat_fold_update(win: *mut core::ffi::c_void, top: i32, bottom: i32);
    pub fn reovim_upcall_feat_fold_update_all(win: *mut core::ffi::c_void);
    pub safe fn reovim_upcall_feat_fold_open_cursor();
    pub fn reovim_upcall_feat_fold_method_manual(win: *mut core::ffi::c_void) -> bool;
    pub safe fn reovim_upcall_feat_ex_aborting() -> bool;
    pub safe fn reovim_upcall_feat_ex_discard_current_exception();
    pub safe fn reovim_upcall_feat_ex_aborted_in_try() -> bool;
    pub fn reovim_upcall_feat_ex_exception_state_save(estate: *mut core::ffi::c_void);
    pub safe fn reovim_upcall_feat_ex_exception_state_clear();
    pub fn reovim_upcall_feat_ex_exception_state_restore(estate: *mut core::ffi::c_void);
    pub safe fn reovim_upcall_feat_ex_update_force_abort();
    pub fn reovim_upcall_feat_ex_report_make_pending(pending: i32, value: *mut core::ffi::c_void);
    pub fn reovim_upcall_feat_ex_cleanup_conditionals(
        stack: *mut core::ffi::c_void,
        searched: i32,
        inclusive: i32,
    ) -> i32;
    pub fn reovim_upcall_feat_ex_cstack_index(stack: *const core::ffi::c_void) -> i32;
    pub fn reovim_upcall_feat_ex_finish_cstack(stack: *mut core::ffi::c_void) -> bool;
    pub fn reovim_upcall_feat_prof_time_msg(mesg: *const u8, start: *const core::ffi::c_void);
    pub fn reovim_upcall_feat_prof_startup_message(
        mesg: *const u8,
        start: *const core::ffi::c_void,
    );
    pub safe fn reovim_upcall_feat_prof_reset();
    pub safe fn reovim_upcall_feat_prof_script_line_start();
    pub safe fn reovim_upcall_feat_prof_script_line_end();
    pub fn reovim_upcall_feat_prof_child_enter(time: *mut u64);
    pub fn reovim_upcall_feat_prof_child_exit(time: *mut u64);
    pub fn reovim_upcall_feat_prof_init(item: *mut core::ffi::c_void);
    pub safe fn reovim_upcall_feat_prof_start() -> u64;
    pub safe fn reovim_upcall_feat_prof_end(start: u64) -> u64;
    pub safe fn reovim_upcall_feat_prof_sub_wait(wait: u64, elapsed: u64) -> u64;
    pub safe fn reovim_upcall_feat_prof_add(total: u64, elapsed: u64) -> u64;
    pub safe fn reovim_upcall_feat_prof_self(own: u64, elapsed: u64, children: u64) -> u64;
    pub safe fn reovim_upcall_feat_prof_time_pop(relative: u64);
    pub fn reovim_upcall_feat_prof_time_push(relative: *mut u64, start: *mut u64);
    pub fn reovim_upcall_feat_pty_proc_spawn(ptyproc: *mut core::ffi::c_void) -> i32;
    pub fn reovim_upcall_feat_pty_proc_tty_name(ptyproc: *mut core::ffi::c_void) -> *const u8;
    pub fn reovim_upcall_feat_pty_proc_resize(
        ptyproc: *mut core::ffi::c_void,
        width: u16,
        height: u16,
    );
    pub fn reovim_upcall_feat_pty_proc_resume(ptyproc: *mut core::ffi::c_void);
    pub fn reovim_upcall_feat_pty_proc_flush_master(ptyproc: *mut core::ffi::c_void);
    pub fn reovim_upcall_feat_pty_proc_close(ptyproc: *mut core::ffi::c_void);
    pub fn reovim_upcall_feat_pty_proc_close_master(ptyproc: *mut core::ffi::c_void);
    pub fn reovim_upcall_feat_pty_proc_teardown(loop_: *mut core::ffi::c_void);
    #[cfg(unix)]
    pub fn reovim_upcall_feat_handle_pty_child_signal(handle: *mut core::ffi::c_void, signal: i32);
    #[cfg(windows)]
    pub fn reovim_upcall_feat_handle_win_pty_connect_complete(
        req: *mut core::ffi::c_void,
        status: i32,
    );
    pub fn reovim_upcall_feat_pty_proc_init(
        out: *mut core::ffi::c_void,
        loop_: *mut core::ffi::c_void,
        data: *mut core::ffi::c_void,
    );
    pub fn reovim_upcall_feat_os_proc_children(
        pid: i32,
        out: *mut *mut i32,
        count: *mut usize,
    ) -> i32;
    pub safe fn reovim_upcall_feat_os_proc_running(pid: i32) -> bool;
    pub safe fn reovim_upcall_feat_os_proc_tree_kill(pid: i32, sig: i32) -> bool;
    #[cfg(windows)]
    pub fn reovim_upcall_feat_os_proc_info(pid: i32, arena: *mut Arena) -> ApiDict;
    pub fn reovim_upcall_feat_os_libcall(
        libname: *const u8,
        funcname: *const u8,
        argv: *const u8,
        argi: i32,
        str_out: *mut *mut u8,
        int_out: *mut i32,
    ) -> bool;
    pub safe fn reovim_upcall_feat_os_get_total_mem_kib() -> u64;
    pub safe fn reovim_upcall_feat_os_signal_init();
    pub safe fn reovim_upcall_feat_os_signal_teardown();
    pub safe fn reovim_upcall_feat_os_signal_stop();
    pub safe fn reovim_upcall_feat_os_signal_reject_deadly();
    pub safe fn reovim_upcall_feat_os_signal_accept_deadly();
}

macro_rules! eval_fn_wrap {
    ($pub_name:ident => $up:ident) => {
        pub unsafe extern "C" fn $pub_name(
            a: *mut crate::value::Value,
            r: *mut crate::value::Value,
            d: crate::value::abi_types::EvalFuncData,
        ) {
            // SAFETY: Caller obeys `eval_funcs.rs` builtin ABI.
            unsafe { $up(a, r, d) }
        }
    };
}
eval_fn_wrap!(f_getcmdcomplpat => reovim_upcall_feat_cmp_f_getcmdcomplpat);
eval_fn_wrap!(f_getcmdcompltype => reovim_upcall_feat_cmp_f_getcmdcompltype);
eval_fn_wrap!(f_getcmdline => reovim_upcall_feat_cmp_f_getcmdline);
eval_fn_wrap!(f_getcmdpos => reovim_upcall_feat_cmp_f_getcmdpos);
eval_fn_wrap!(f_getcmdprompt => reovim_upcall_feat_cmp_f_getcmdprompt);
eval_fn_wrap!(f_getcmdscreenpos => reovim_upcall_feat_cmp_f_getcmdscreenpos);
eval_fn_wrap!(f_getcmdtype => reovim_upcall_feat_cmp_f_getcmdtype);
eval_fn_wrap!(f_setcmdline => reovim_upcall_feat_cmp_f_setcmdline);
eval_fn_wrap!(f_setcmdpos => reovim_upcall_feat_cmp_f_setcmdpos);
eval_fn_wrap!(f_wildtrigger => reovim_upcall_feat_cmp_f_wildtrigger);
eval_fn_wrap!(f_cmdcomplete_info => reovim_upcall_feat_cmp_f_cmdcomplete_info);
eval_fn_wrap!(f_getcompletion => reovim_upcall_feat_cmp_f_getcompletion);
eval_fn_wrap!(f_getcompletiontype => reovim_upcall_feat_cmp_f_getcompletiontype);

#[unsafe(no_mangle)]
pub unsafe extern "C" fn did_set_cedit(args: *mut crate::options::OptionSet) -> *const u8 {
    // SAFETY: Caller obeys `options_table.rs` callback ABI.
    unsafe { reovim_upcall_feat_cmp_did_set_cedit(args.cast()) }
}

/// Direct-symbol table wrapper for `ex_cmds_defs.rs` (`:tags`), resolved via `reovim_upcall_feat_tag_do_tags`.
pub unsafe extern "C-unwind" fn do_tags(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI; signature checked in `upcall_checks_features`.
    unsafe { reovim_upcall_feat_tag_do_tags(eap) }
}

/// Direct-symbol table wrappers for `ex_cmds_defs.rs` quickfix commands.
pub unsafe extern "C-unwind" fn ex_cbelow(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_ex_cbelow(eap) }
}
pub unsafe extern "C-unwind" fn ex_cbottom(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_ex_cbottom(eap) }
}
pub unsafe extern "C-unwind" fn ex_cbuffer(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_ex_cbuffer(eap) }
}
pub unsafe extern "C-unwind" fn ex_cc(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_ex_cc(eap) }
}
pub unsafe extern "C-unwind" fn ex_cclose(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_ex_cclose(eap) }
}
pub unsafe extern "C-unwind" fn ex_cexpr(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_ex_cexpr(eap) }
}
pub unsafe extern "C-unwind" fn ex_cfile(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_ex_cfile(eap) }
}
pub unsafe extern "C-unwind" fn ex_cnext(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_ex_cnext(eap) }
}
pub unsafe extern "C-unwind" fn ex_copen(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_ex_copen(eap) }
}
pub unsafe extern "C-unwind" fn ex_cwindow(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_ex_cwindow(eap) }
}
pub unsafe extern "C-unwind" fn ex_helpgrep(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_ex_helpgrep(eap) }
}
pub unsafe extern "C-unwind" fn ex_make(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_ex_make(eap) }
}
pub unsafe extern "C-unwind" fn ex_vimgrep(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_ex_vimgrep(eap) }
}
pub unsafe extern "C-unwind" fn qf_age(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_qf_age(eap) }
}
pub unsafe extern "C-unwind" fn qf_history(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_qf_history(eap) }
}
pub unsafe extern "C-unwind" fn qf_list(eap: *mut c_void) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_feat_qf_qf_list(eap) }
}

#[cfg(test)]
pub use test_stubs::*;

#[cfg(test)]
#[allow(dead_code, unused_variables, clippy::missing_safety_doc)]
mod test_stubs {
    use super::*;
    pub extern "C-unwind" fn reovim_upcall_feat_tag_free_tagfunc_option() {}
    pub extern "C-unwind" fn reovim_upcall_feat_tag_set_ref_in_tagfunc(_: i32) -> bool {
        false
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_set_buflocal_tfu_callback(
        _: *mut c_void,
    ) {
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_do_tag(
        _: *mut u8,
        _: i32,
        _: i32,
        _: i32,
        _: bool,
    ) {
    }
    pub extern "C-unwind" fn reovim_upcall_feat_tag_freematch() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_find_tags(
        _: *mut u8,
        _: *mut i32,
        _: *mut *mut *mut u8,
        _: i32,
        _: i32,
        _: *mut u8,
    ) -> i32 {
        0
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_get_tagfname(
        _: *mut c_void,
        _: i32,
        _: *mut u8,
    ) -> i32 {
        0
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_tagname_free(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_tagstack_clear_entry(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_expand_tags(
        _: bool,
        _: *mut u8,
        _: *mut i32,
        _: *mut *mut *mut u8,
    ) -> i32 {
        0
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_get_tags(
        _: *mut crate::value::List,
        _: *mut u8,
        _: *mut u8,
    ) -> i32 {
        0
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_get_tagstack(
        _: *mut c_void,
        _: *mut c_void,
    ) {
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_set_tagstack(
        _: *mut c_void,
        _: *const c_void,
        _: i32,
    ) -> i32 {
        0
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_do_tags(_: *mut c_void) {}

    // --- F2: quickfix ---
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cbelow(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cbottom(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cbuffer(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cc(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cclose(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cexpr(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cfile(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cnext(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_copen(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cwindow(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_helpgrep(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_make(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_vimgrep(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_qf_age(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_qf_history(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_qf_list(_: *mut c_void) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_current_entry(_: *mut c_void) -> i32 {
        0
    }
    pub extern "C-unwind" fn reovim_upcall_feat_qf_set_ref_in_quickfix(_: i32) -> bool {
        false
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_init(
        _: *mut c_void,
        _: *const u8,
        _: *mut u8,
        _: i32,
        _: *const u8,
        _: *mut u8,
    ) -> i32 {
        0
    }
    pub extern "C-unwind" fn reovim_upcall_feat_qf_resize_stack(_: i32) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ll_resize_stack(_: *mut c_void, _: i32) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_jump(
        _: *mut c_void,
        _: i32,
        _: i32,
        _: i32,
    ) {
    }
    pub extern "C-unwind" fn reovim_upcall_feat_qf_stack_get_bufnr() -> i32 {
        0
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_copy_loclist_stack(
        _: *mut c_void,
        _: *mut c_void,
    ) {
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_free_all(_: *mut c_void) {}
    pub extern "C-unwind" fn reovim_upcall_feat_qf_view_result(_: bool) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_get_cur_idx(_: *mut c_void) -> usize {
        0
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_get_cur_valid_idx(_: *mut c_void) -> i32 {
        0
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_get_valid_size(_: *mut c_void) -> usize {
        0
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_get_size(_: *mut c_void) -> usize {
        0
    }
    pub extern "C-unwind" fn reovim_upcall_feat_qf_grep_internal(_: i32) -> i32 {
        0
    }
    pub extern "C-unwind" fn reovim_upcall_feat_qf_init_stack() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_mark_adjust(
        _: *mut c_void,
        _: *mut c_void,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
    ) -> bool {
        false
    }

    macro_rules! stub_zero {
        (safe: $($n:ident($($t:ty),*) $(-> $r:ty)?;)*) => {$(
            #[allow(clippy::too_many_arguments)]
            pub extern "C-unwind" fn $n($(_: $t),*) $(-> $r)? {
                // SAFETY: Return types are plain C POD / bool / pointers / unit.
                unsafe { core::mem::zeroed() }
            }
        )*};
        ($($n:ident($($t:ty),*) $(-> $r:ty)?;)*) => {$(
            #[allow(clippy::too_many_arguments)]
            pub unsafe extern "C-unwind" fn $n($(_: $t),*) $(-> $r)? {
                // SAFETY: Return types are plain C POD / bool / pointers / unit.
                unsafe { core::mem::zeroed() }
            }
        )*};
    }

    stub_zero! {
        reovim_upcall_feat_cmp_escape_text(*const u8, *const u8) -> *mut u8;
        reovim_upcall_feat_cmp_cmdline_fuzzy_complete(*const u8) -> bool;
        reovim_upcall_feat_cmp_vim_strsave_fnameescape(*const u8, i32) -> *mut u8;
        reovim_upcall_feat_cmp_tilde_replace(*const u8, i32, *mut *mut u8);
        reovim_upcall_feat_cmp_cmdline_paste_str(*const u8, bool);
        reovim_upcall_feat_cmp_set_cmd_context(*mut c_void, *mut u8, i32, i32, i32);
        reovim_upcall_feat_cmp_expand_cmdline(*mut c_void, *const u8, i32, *mut i32, *mut *mut *mut u8) -> i32;
        reovim_upcall_feat_cmp_addstar(*mut u8, usize, i32) -> *mut u8;
        reovim_upcall_feat_cmp_get_list_range(*mut *mut u8, *mut i32, *mut i32) -> i32;
        reovim_upcall_feat_cmp_script_get(*mut c_void, *mut usize) -> *mut u8;
        reovim_upcall_feat_cmp_getcmdline_prompt(i32, *const u8, i32, i32, *const u8, crate::value::Callback, bool, *mut bool) -> *mut u8;
        reovim_upcall_feat_cmp_getexline(i32, *mut c_void, i32, bool) -> *mut u8;
        reovim_upcall_feat_cmp_get_user_input(*const crate::value::Value, *mut crate::value::Value, bool, bool);
        reovim_upcall_feat_cmp_ui_ext_cmdline_block_append(usize, *const u8);
        reovim_upcall_feat_cmp_expand_init(*mut c_void);
        reovim_upcall_feat_cmp_expand_one(*mut c_void, *mut u8, *mut u8, i32, i32) -> *mut u8;
        reovim_upcall_feat_cmp_expand_cleanup(*mut c_void);
        reovim_upcall_feat_cmp_expand_generic(*const u8, *mut c_void, *mut c_void, *mut *mut *mut u8, *mut i32, crate::options::OptionGetter, bool);
        reovim_upcall_feat_cmp_add_win_cmd_modifiers(*mut u8, *const c_void, *mut bool) -> usize;
        reovim_upcall_feat_cmp_cmdcomplete_str_to_type(*const u8) -> i32;
        reovim_upcall_feat_cmp_cmdcomplete_type_to_str(i32, *const u8) -> *mut u8;
        reovim_upcall_feat_cmp_do_ucmd(*mut c_void, bool) -> i32;
        reovim_upcall_feat_cmp_find_ucmd(*mut c_void, *mut u8, *mut i32, *mut c_void, *mut i32) -> *mut u8;
        reovim_upcall_feat_cmp_parse_compl_arg(*const u8, i32, *mut i32, *mut u32, *mut *mut u8) -> i32;
        reovim_upcall_feat_cmp_set_context_in_user_cmd(*mut c_void, *const u8) -> *const u8;
        reovim_upcall_feat_cmp_set_context_in_user_cmdarg(*const u8, *const u8, u32, i32, *mut c_void, bool) -> *const u8;
        reovim_upcall_feat_cmp_uc_mods(*mut u8, *const c_void, bool) -> usize;
        reovim_upcall_feat_cmp_f_getcmdcomplpat(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_feat_cmp_f_getcmdcompltype(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_feat_cmp_f_getcmdline(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_feat_cmp_f_getcmdpos(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_feat_cmp_f_getcmdprompt(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_feat_cmp_f_getcmdscreenpos(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_feat_cmp_f_getcmdtype(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_feat_cmp_f_setcmdline(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_feat_cmp_f_setcmdpos(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_feat_cmp_f_wildtrigger(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_feat_cmp_f_cmdcomplete_info(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_feat_cmp_f_getcompletion(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_feat_cmp_f_getcompletiontype(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_feat_cmp_did_set_cedit(*mut c_void) -> *const u8;
        reovim_upcall_feat_cmp_free_ucmd(*mut c_void);
        reovim_upcall_feat_cmp_uc_add_command(*const u8, usize, *const u8, u32, i64, i32, i32, *mut u8, i32, i32, i32, i32, i32, bool) -> i32;
        reovim_upcall_feat_cmp_parse_addr_type_arg(*mut u8, i32, *mut i32) -> i32;
        reovim_upcall_feat_cmp_commands_array(*mut c_void, *mut c_void) -> crate::script::api_object::ApiDict;
    }

    stub_zero! {
        safe:
        reovim_upcall_feat_cmp_text_locked() -> bool;
        reovim_upcall_feat_cmp_curbuf_locked() -> bool;
        reovim_upcall_feat_cmp_allbuf_locked() -> bool;
        reovim_upcall_feat_cmp_text_or_buf_locked() -> bool;
        reovim_upcall_feat_cmp_text_locked_msg();
        reovim_upcall_feat_cmp_get_text_locked_msg() -> *const u8;
        reovim_upcall_feat_cmp_compute_cmdrow();
        reovim_upcall_feat_cmp_gotocmdline(bool);
        reovim_upcall_feat_cmp_redrawcmd();
        reovim_upcall_feat_cmp_redrawcmdline();
        reovim_upcall_feat_cmp_cmdline_ui_flush();
        reovim_upcall_feat_cmp_cmdline_screen_cleared();
        reovim_upcall_feat_cmp_cmdline_pum_display(bool);
        reovim_upcall_feat_cmp_cmdline_pum_active() -> bool;
        reovim_upcall_feat_cmp_putcmdline(i8, bool);
        reovim_upcall_feat_cmp_unputcmdline();
        reovim_upcall_feat_cmp_getcmdline(i32, i32, i32, bool) -> *mut u8;
        reovim_upcall_feat_cmp_cmdpreview_get_bufnr() -> i32;
        reovim_upcall_feat_cmp_cmdpreview_get_ns() -> i32;
        reovim_upcall_feat_cmp_ui_ext_cmdline_block_leave();
        reovim_upcall_feat_cmp_cmdline_overstrike() -> bool;
        reovim_upcall_feat_cmp_cmdline_at_end() -> bool;
        reovim_upcall_feat_cmp_get_cmdline_firstc() -> i32;
        reovim_upcall_feat_cmp_get_cmdline_info() -> *mut c_void;
        reovim_upcall_feat_cmp_cmdline_compl_pattern() -> *mut u8;
        reovim_upcall_feat_cmp_cmdline_compl_is_fuzzy() -> bool;
        reovim_upcall_feat_cmp_expand_user_command_name(i32) -> *mut u8;
        reovim_upcall_feat_cmp_get_user_command_name(i32, i32) -> *mut u8;
        reovim_upcall_feat_cmp_ucmds_ptr() -> *mut crate::garray::GArray;
    }
}

/// Link stubs for `cargo test -p reovim-state`: these downcalls are defined in sibling crates.
#[cfg(test)]
mod link_test_stubs_split {
    #[allow(unused_imports)]
    use super::*;
    crate::upcall_link_test_stubs! {
        reovim_upcall_feat_fold_find_wl_entry(*mut core::ffi::c_void, i32) -> i32;
        reovim_upcall_feat_fold_has_any_folding(*mut core::ffi::c_void) -> i32;
        reovim_upcall_feat_fold_has_folding(*mut core::ffi::c_void, i32, *mut i32, *mut i32) -> bool;
        reovim_upcall_feat_fold_has_folding_win(*mut core::ffi::c_void, i32, *mut i32, *mut i32, bool, *mut core::ffi::c_void) -> bool;
        reovim_upcall_feat_fold_method_manual(*mut core::ffi::c_void) -> bool;
        reovim_upcall_feat_fold_update(*mut core::ffi::c_void, i32, i32);
        reovim_upcall_feat_fold_update_all(*mut core::ffi::c_void);
        reovim_upcall_feat_pty_proc_close(*mut core::ffi::c_void);
        reovim_upcall_feat_pty_proc_close_master(*mut core::ffi::c_void);
        reovim_upcall_feat_pty_proc_flush_master(*mut core::ffi::c_void);
        reovim_upcall_feat_pty_proc_teardown(*mut core::ffi::c_void);
    }
    crate::upcall_link_test_stubs! {
        safe:
        reovim_upcall_feat_ex_aborting() -> bool;
        reovim_upcall_feat_os_proc_running(i32) -> bool;
        reovim_upcall_feat_os_proc_tree_kill(i32, i32) -> bool;
        reovim_upcall_feat_os_signal_reject_deadly();
        reovim_upcall_feat_os_signal_teardown();
    }
}
