//! Parallel sibling feature crate (`reovim-features`): `tag` (and upcoming
//! `quickfix`, `completion`) depending only on `reovim-base` + `reovim-state`.
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]

pub(crate) use reovim_options::options;
pub(crate) use reovim_state::*;

pub mod completion;
pub mod ex_eval;
pub mod fold;
pub mod os_libcall;
pub mod os_proc;
#[cfg(unix)]
pub mod os_pty;
pub mod os_signal;
#[cfg(windows)]
pub mod os_win_pty;
pub mod profile;
pub mod profile_retired;
pub mod quickfix;
pub mod tag;

/// Link-time downcall shims for `reovim-state` / `reovim-edit` callers (`upcalls_features.rs`).
pub mod upcall_exports {
    use crate::tag::retired as tr;
    use core::ffi::c_void;

    #[unsafe(export_name = "reovim_upcall_feat_tag_free_tagfunc_option")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_free_tagfunc_option() {
        #[cfg(feature = "exitfree")]
        // SAFETY: Matches `free_tagfunc_option` contract under `exitfree`.
        unsafe {
            tr::free_tagfunc_option();
        }
    }
    #[unsafe(export_name = "reovim_upcall_feat_tag_set_ref_in_tagfunc")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_set_ref_in_tagfunc(
        copy_id: i32,
    ) -> bool {
        // SAFETY: Caller obeys `set_ref_in_tagfunc` GC contract.
        unsafe { tr::set_ref_in_tagfunc(copy_id) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_tag_set_buflocal_tfu_callback")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_set_buflocal_tfu_callback(
        buf: *mut c_void,
    ) {
        // SAFETY: Caller passes valid `buf_T*`.
        unsafe { tr::set_buflocal_tfu_callback(buf) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_tag_do_tag")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_do_tag(
        tag: *mut u8,
        kind: i32,
        count: i32,
        forceit: i32,
        verbose: bool,
    ) {
        // SAFETY: Caller obeys `do_tag` C ABI contract.
        unsafe { tr::do_tag(tag, kind, count, forceit, verbose) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_tag_freematch")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_freematch() {
        // SAFETY: Global tag match state is owned by main thread.
        unsafe { tr::tag_freematch() }
    }
    #[unsafe(export_name = "reovim_upcall_feat_tag_find_tags")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_find_tags(
        pat: *mut u8,
        num_matches: *mut i32,
        matchesp: *mut *mut *mut u8,
        flags: i32,
        mincount: i32,
        buf_ffname: *mut u8,
    ) -> i32 {
        // SAFETY: Caller obeys `find_tags` C ABI contract.
        unsafe { tr::find_tags(pat, num_matches, matchesp, flags, mincount, buf_ffname) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_tag_get_tagfname")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_get_tagfname(
        tnp: *mut c_void,
        first: i32,
        buf: *mut u8,
    ) -> i32 {
        // SAFETY: Caller passes valid `tagname_T*` and output buffer.
        unsafe { tr::get_tagfname(tnp.cast(), first, buf) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_tag_tagname_free")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_tagname_free(tnp: *mut c_void) {
        // SAFETY: Caller passes valid `tagname_T*`.
        unsafe { tr::tagname_free(tnp.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_tag_tagstack_clear_entry")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_tagstack_clear_entry(item: *mut c_void) {
        // SAFETY: Caller passes valid `taggy_T*`.
        unsafe { tr::tagstack_clear_entry(item.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_tag_expand_tags")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_expand_tags(
        tagnames: bool,
        pat: *mut u8,
        num_file: *mut i32,
        file: *mut *mut *mut u8,
    ) -> i32 {
        // SAFETY: Caller obeys `expand_tags` C ABI contract.
        unsafe { tr::expand_tags(tagnames, pat, num_file, file) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_tag_get_tags")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_get_tags(
        list: *mut crate::value::List,
        pat: *mut u8,
        buf_fname: *mut u8,
    ) -> i32 {
        // SAFETY: Caller passes valid `list_T*` and C strings.
        unsafe { tr::get_tags(list, pat, buf_fname) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_tag_get_tagstack")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_get_tagstack(
        wp: *mut c_void,
        retdict: *mut c_void,
    ) {
        // SAFETY: Caller passes valid `win_T*` and `dict_T*`.
        unsafe { tr::get_tagstack(wp, retdict.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_tag_set_tagstack")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_set_tagstack(
        wp: *mut c_void,
        dict: *const c_void,
        action: i32,
    ) -> i32 {
        // SAFETY: Caller passes valid `win_T*` and `const dict_T*`.
        unsafe { tr::set_tagstack(wp, dict.cast(), action) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_tag_do_tags")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_tag_do_tags(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI for `:tags`.
        unsafe { tr::do_tags(eap) }
    }

    // --- F2: quickfix ---
    use crate::quickfix::retired as qr;

    #[unsafe(export_name = "reovim_upcall_feat_qf_ex_cbelow")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cbelow(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::ex_cbelow(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_ex_cbottom")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cbottom(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::ex_cbottom(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_ex_cbuffer")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cbuffer(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::ex_cbuffer(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_ex_cc")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cc(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::ex_cc(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_ex_cclose")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cclose(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::ex_cclose(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_ex_cexpr")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cexpr(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::ex_cexpr(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_ex_cfile")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cfile(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::ex_cfile(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_ex_cnext")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cnext(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::ex_cnext(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_ex_copen")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_copen(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::ex_copen(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_ex_cwindow")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_cwindow(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::ex_cwindow(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_ex_helpgrep")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_helpgrep(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::ex_helpgrep(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_ex_make")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_make(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::ex_make(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_ex_vimgrep")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ex_vimgrep(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::ex_vimgrep(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_qf_age")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_qf_age(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::qf_age(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_qf_history")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_qf_history(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::qf_history(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_qf_list")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_qf_list(eap: *mut c_void) {
        // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
        unsafe { qr::qf_list(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_current_entry")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_current_entry(wp: *mut c_void) -> i32 {
        // SAFETY: Caller passes valid `win_T*` or null.
        unsafe { qr::qf_current_entry(wp) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_set_ref_in_quickfix")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_set_ref_in_quickfix(
        copy_id: i32,
    ) -> bool {
        // SAFETY: Caller runs under GC mark pass.
        unsafe { qr::set_ref_in_quickfix(copy_id) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_init")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_init(
        wp: *mut c_void,
        efile: *const u8,
        errorformat: *mut u8,
        newlist: i32,
        qf_title: *const u8,
        enc: *mut u8,
    ) -> i32 {
        // SAFETY: Caller obeys Neovim `qf_init` C ABI.
        unsafe { qr::qf_init(wp, efile, errorformat, newlist, qf_title, enc) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_resize_stack")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_resize_stack(n: i32) {
        // SAFETY: Caller obeys Neovim `qf_resize_stack` C ABI.
        unsafe { qr::qf_resize_stack(n) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_ll_resize_stack")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_ll_resize_stack(wp: *mut c_void, n: i32) {
        // SAFETY: Caller passes valid `win_T*`.
        unsafe { qr::ll_resize_stack(wp, n) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_jump")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_jump(
        qi: *mut c_void,
        dir: i32,
        errornr: i32,
        forceit: i32,
    ) {
        // SAFETY: Caller passes valid `qf_info_T*` or null.
        unsafe { qr::qf_jump(qi.cast(), dir, errornr, forceit) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_stack_get_bufnr")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_stack_get_bufnr() -> i32 {
        // SAFETY: Caller obeys Neovim `qf_stack_get_bufnr` C ABI.
        unsafe { qr::qf_stack_get_bufnr() }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_copy_loclist_stack")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_copy_loclist_stack(
        from: *mut c_void,
        to: *mut c_void,
    ) {
        // SAFETY: Caller passes valid `win_T*` pair.
        unsafe { qr::copy_loclist_stack(from, to) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_free_all")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_free_all(wp: *mut c_void) {
        // SAFETY: Caller passes valid `win_T*` or null.
        unsafe { qr::qf_free_all(wp) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_view_result")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_view_result(split: bool) {
        // SAFETY: Caller obeys Neovim `qf_view_result` C ABI.
        unsafe { qr::qf_view_result(split) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_get_cur_idx")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_get_cur_idx(eap: *mut c_void) -> usize {
        // SAFETY: Caller passes valid `exarg_T*`.
        unsafe { qr::qf_get_cur_idx(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_get_cur_valid_idx")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_get_cur_valid_idx(
        eap: *mut c_void,
    ) -> i32 {
        // SAFETY: Caller passes valid `exarg_T*`.
        unsafe { qr::qf_get_cur_valid_idx(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_get_valid_size")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_get_valid_size(
        eap: *mut c_void,
    ) -> usize {
        // SAFETY: Caller passes valid `exarg_T*`.
        unsafe { qr::qf_get_valid_size(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_get_size")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_get_size(eap: *mut c_void) -> usize {
        // SAFETY: Caller passes valid `exarg_T*`.
        unsafe { qr::qf_get_size(eap.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_grep_internal")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_grep_internal(cmdidx: i32) -> i32 {
        // SAFETY: Caller passes valid Ex command index.
        unsafe { qr::grep_internal(cmdidx) }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_init_stack")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_init_stack() {
        // SAFETY: Runs during editor startup.
        unsafe { qr::qf_init_stack() }
    }
    #[unsafe(export_name = "reovim_upcall_feat_qf_mark_adjust")]
    pub unsafe extern "C-unwind" fn reovim_upcall_feat_qf_mark_adjust(
        buf: *mut c_void,
        wp: *mut c_void,
        line1: i32,
        line2: i32,
        amount: i32,
        amount_after: i32,
    ) -> bool {
        // SAFETY: Caller obeys Neovim `qf_mark_adjust` C ABI.
        unsafe { qr::qf_mark_adjust(buf, wp, line1, line2, amount, amount_after) }
    }

    // --- F5: completion ---
    use crate::completion::{
        self as co, boundary as cob, ex_getln_retired as cog, retired as cor, user as cou,
        user_context::usercmd_retired as couc,
    };
    use crate::options::{OptionGetter, OptionHost};
    use crate::value::abi_types::EvalFuncData;
    use crate::value::{Callback, Value};

    const OPT: *const OptionHost = (&raw const crate::options::retired::REOVIM_OPTION_HOST).cast();
    const BND: *const cob::BoundaryHost = &raw const cog::reovim_command_boundary_host;

    macro_rules! cmp_e {
        ($n:ident, ($($a:ident: $t:ty),*) $(-> $r:ty)?, $body:expr) => {
            #[allow(clippy::too_many_arguments, unused_unsafe)]
            #[unsafe(export_name = stringify!($n))]
            pub unsafe extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
                // SAFETY: Completion link-time upcall shim; caller satisfies editor invariants.
                unsafe { $body }
            }
        };
    }

    // Moved directly from upcall_exports_l4.rs (zero double-hop):
    cmp_e!(reovim_upcall_l4e_ends_excmd, (a: i32) -> i32, cou::reovim_ends_excmd(a));
    cmp_e!(reovim_upcall_l4e_compl_use_pum, (a: bool) -> bool, cob::reovim_cmdline_compl_use_pum(a, BND));
    cmp_e!(reovim_upcall_l4e_cmdline_last_prompt_id, () -> u32, cob::reovim_get_cmdline_last_prompt_id(BND));
    cmp_e!(reovim_upcall_l4e_expand_init, (a: *mut c_void), cob::reovim_ExpandInit(a, BND));
    cmp_e!(reovim_upcall_l4e_init_incsearch, (a: *mut c_void), cob::reovim_init_incsearch_state(a, BND));
    cmp_e!(reovim_upcall_l4e_ui_ext_cmdline_hide, (a: bool), cob::reovim_ui_ext_cmdline_hide(a, BND));
    cmp_e!(reovim_upcall_l4e_check_opt_wim, () -> i32, co::reovim_check_opt_wim(OPT));
    cmp_e!(reovim_upcall_l4e_expand_generic, (a: *const u8, b: *mut c_void, c: *mut c_void, d: *mut *mut *mut u8, e: *mut i32, f: OptionGetter, g: bool), co::reovim_ExpandGeneric(a, b, c.cast(), d, e, f, g, OPT));
    cmp_e!(reovim_upcall_l4e_set_ctx_wildcard, (a: *mut c_void, b: *const u8, c: bool, d: *mut c_void, e: *mut i32), co::reovim_set_context_for_wildcard_arg(a, b, c, d, e, OPT));
    cmp_e!(reovim_upcall_l4e_gotocmdline, (a: bool), co::reovim_gotocmdline(a, OPT));
    cmp_e!(reovim_upcall_l4e_cmdline_edit_key, () -> *mut i32, cog::c_reovim_cmdline_edit_key());
    cmp_e!(reovim_upcall_l4e_globpath, (a: *mut u8, b: *mut u8, c: *mut crate::garray::GArray, d: i32, e: bool), cor::globpath(a, b, c, d, e));
    cmp_e!(reovim_upcall_l4e_get_list_range, (a: *mut *mut u8, b: *mut i32, c: *mut i32) -> i32, co::reovim_get_list_range(a, b, c, OPT));
    cmp_e!(reovim_upcall_l4e_cmdline_init, (), cob::cmdline_init());
    cmp_e!(reovim_upcall_l4e_ex_comclear, (a: *mut c_void), couc::ex_comclear(a));
    cmp_e!(reovim_upcall_l4e_text_locked, () -> bool, cog::c_text_locked());
    cmp_e!(
        reovim_upcall_l4e_text_locked_msg,
        (),
        cog::c_text_locked_msg()
    );
    cmp_e!(reovim_upcall_l4e_expand_one, (a: *mut c_void, b: *mut u8, c: *mut u8, d: i32, e: i32) -> *mut u8, co::reovim_ExpandOne(a, b, c, d, e, OPT));
    cmp_e!(reovim_upcall_l4e_expand_cleanup, (a: *mut c_void), co::reovim_ExpandCleanup(a, OPT));
    cmp_e!(reovim_upcall_l4e_is_in_cmdwin, () -> bool, cob::reovim_is_in_cmdwin(BND));
    cmp_e!(reovim_upcall_l4e_text_or_buf_locked, () -> bool, co::reovim_text_or_buf_locked(OPT));
    cmp_e!(
        reovim_upcall_l4e_compute_cmdrow,
        (),
        co::reovim_compute_cmdrow(OPT)
    );
    cmp_e!(reovim_upcall_l4e_curbuf_locked, () -> bool, co::reovim_curbuf_locked(OPT));
    cmp_e!(reovim_upcall_l4e_cmdline_fuzzy_complete, (a: *const u8) -> bool, co::reovim_cmdline_fuzzy_complete(a, OPT));
    cmp_e!(reovim_upcall_l4e_uc_clear, (a: *mut c_void), couc::uc_clear(a.cast()));

    // Facade shims:
    cmp_e!(reovim_upcall_feat_cmp_escape_text, (text: *const u8, chars: *const u8) -> *mut u8, co::escape_text(&*OPT, text, chars));
    cmp_e!(reovim_upcall_feat_cmp_cmdline_fuzzy_complete, (text: *const u8) -> bool, co::reovim_cmdline_fuzzy_complete(text, OPT));
    cmp_e!(reovim_upcall_feat_cmp_vim_strsave_fnameescape, (filename: *const u8, kind: i32) -> *mut u8, co::reovim_vim_strsave_fnameescape(filename, kind, OPT));
    cmp_e!(reovim_upcall_feat_cmp_tilde_replace, (pattern: *const u8, count: i32, files: *mut *mut u8), co::reovim_tilde_replace(pattern, count, files, OPT));
    cmp_e!(reovim_upcall_feat_cmp_text_locked, () -> bool, cog::c_text_locked());
    cmp_e!(reovim_upcall_feat_cmp_curbuf_locked, () -> bool, cog::c_curbuf_locked());
    cmp_e!(reovim_upcall_feat_cmp_allbuf_locked, () -> bool, cog::c_allbuf_locked());
    cmp_e!(reovim_upcall_feat_cmp_text_or_buf_locked, () -> bool, cog::c_text_or_buf_locked());
    cmp_e!(
        reovim_upcall_feat_cmp_text_locked_msg,
        (),
        cog::c_text_locked_msg()
    );
    cmp_e!(reovim_upcall_feat_cmp_get_text_locked_msg, () -> *const u8, cog::c_get_text_locked_msg());
    cmp_e!(
        reovim_upcall_feat_cmp_compute_cmdrow,
        (),
        co::reovim_compute_cmdrow(OPT)
    );
    cmp_e!(reovim_upcall_feat_cmp_gotocmdline, (clear: bool), cog::c_gotocmdline(clear));
    cmp_e!(
        reovim_upcall_feat_cmp_redrawcmd,
        (),
        co::reovim_redrawcmd(OPT)
    );
    cmp_e!(
        reovim_upcall_feat_cmp_redrawcmdline,
        (),
        co::reovim_redrawcmdline(OPT)
    );
    cmp_e!(
        reovim_upcall_feat_cmp_cmdline_ui_flush,
        (),
        co::reovim_cmdline_ui_flush(OPT)
    );
    cmp_e!(
        reovim_upcall_feat_cmp_cmdline_screen_cleared,
        (),
        co::reovim_cmdline_screen_cleared(OPT)
    );
    cmp_e!(reovim_upcall_feat_cmp_cmdline_paste_str, (text: *const u8, literally: bool), co::reovim_cmdline_paste_str(text, literally, OPT));
    cmp_e!(reovim_upcall_feat_cmp_cmdline_pum_display, (changed: bool), co::reovim_cmdline_pum_display(changed, OPT));
    cmp_e!(reovim_upcall_feat_cmp_cmdline_pum_active, () -> bool, co::reovim_cmdline_pum_active(OPT));
    cmp_e!(reovim_upcall_feat_cmp_set_cmd_context, (xp: *mut c_void, text: *mut u8, length: i32, column: i32, use_line: i32), co::reovim_set_cmd_context(xp, text, length, column, use_line, OPT));
    cmp_e!(reovim_upcall_feat_cmp_expand_cmdline, (xp: *mut c_void, text: *const u8, column: i32, count: *mut i32, matches: *mut *mut *mut u8) -> i32, co::reovim_expand_cmdline(xp, text, column, count, matches, OPT));
    cmp_e!(reovim_upcall_feat_cmp_addstar, (filename: *mut u8, length: usize, current: i32) -> *mut u8, co::reovim_addstar(filename, length, current, OPT));
    cmp_e!(reovim_upcall_feat_cmp_get_list_range, (text: *mut *mut u8, first: *mut i32, last: *mut i32) -> i32, co::reovim_get_list_range(text, first, last, OPT));
    cmp_e!(reovim_upcall_feat_cmp_putcmdline, (character: i8, shift: bool), co::reovim_putcmdline(character, shift, OPT));
    cmp_e!(
        reovim_upcall_feat_cmp_unputcmdline,
        (),
        co::reovim_unputcmdline(OPT)
    );
    cmp_e!(reovim_upcall_feat_cmp_script_get, (command: *mut c_void, length: *mut usize) -> *mut u8, cog::c_script_get(command, length));
    cmp_e!(reovim_upcall_feat_cmp_getcmdline, (firstc: i32, count: i32, indent: i32, do_concat: bool) -> *mut u8, cog::c_getcmdline(firstc, count, indent, do_concat));
    cmp_e!(reovim_upcall_feat_cmp_getcmdline_prompt, (firstc: i32, prompt: *const u8, hl_id: i32, xp_context: i32, xp_arg: *const u8, cb: Callback, one_key: bool, mouse_used: *mut bool) -> *mut u8, cog::c_getcmdline_prompt(firstc, prompt, hl_id, xp_context, xp_arg, cb, one_key, mouse_used));
    cmp_e!(reovim_upcall_feat_cmp_getexline, (c: i32, cookie: *mut c_void, indent: i32, do_concat: bool) -> *mut u8, cog::c_getexline(c, cookie, indent, do_concat));
    cmp_e!(reovim_upcall_feat_cmp_get_user_input, (argvars: *const Value, rettv: *mut Value, inputdialog: bool, secret: bool), cog::c_get_user_input(argvars, rettv, inputdialog, secret));
    cmp_e!(reovim_upcall_feat_cmp_cmdpreview_get_bufnr, () -> i32, cog::c_cmdpreview_get_bufnr());
    cmp_e!(reovim_upcall_feat_cmp_cmdpreview_get_ns, () -> i32, cog::c_cmdpreview_get_ns());
    cmp_e!(reovim_upcall_feat_cmp_ui_ext_cmdline_block_append, (indent: usize, line: *const u8), cog::c_ui_ext_cmdline_block_append(indent, line));
    cmp_e!(
        reovim_upcall_feat_cmp_ui_ext_cmdline_block_leave,
        (),
        cog::c_ui_ext_cmdline_block_leave()
    );
    cmp_e!(reovim_upcall_feat_cmp_cmdline_overstrike, () -> bool, cob::reovim_cmdline_overstrike(BND));
    cmp_e!(reovim_upcall_feat_cmp_cmdline_at_end, () -> bool, cob::reovim_cmdline_at_end(BND));
    cmp_e!(reovim_upcall_feat_cmp_get_cmdline_firstc, () -> i32, cob::reovim_get_cmdline_firstc(BND));
    cmp_e!(reovim_upcall_feat_cmp_get_cmdline_info, () -> *mut c_void, cob::reovim_get_cmdline_info(BND));
    cmp_e!(reovim_upcall_feat_cmp_cmdline_compl_pattern, () -> *mut u8, cob::reovim_cmdline_compl_pattern(BND));
    cmp_e!(reovim_upcall_feat_cmp_cmdline_compl_is_fuzzy, () -> bool, cob::reovim_cmdline_compl_is_fuzzy(BND));
    cmp_e!(reovim_upcall_feat_cmp_ends_excmd, (c: i32) -> i32, cou::reovim_ends_excmd(c));
    cmp_e!(reovim_upcall_feat_cmp_expand_init, (xp: *mut c_void), cor::ExpandInit(xp));
    cmp_e!(reovim_upcall_feat_cmp_expand_one, (xp: *mut c_void, str: *mut u8, orig: *mut u8, options: i32, mode: i32) -> *mut u8, cor::ExpandOne(xp, str, orig, options, mode));
    cmp_e!(reovim_upcall_feat_cmp_expand_cleanup, (xp: *mut c_void), cor::ExpandCleanup(xp));
    cmp_e!(reovim_upcall_feat_cmp_expand_generic, (pat: *const u8, xp: *mut c_void, regmatch: *mut c_void, matches: *mut *mut *mut u8, num_matches: *mut i32, func: OptionGetter, insensitive: bool), cor::ExpandGeneric(pat, xp, regmatch.cast(), matches, num_matches, func, insensitive));
    cmp_e!(reovim_upcall_feat_cmp_add_win_cmd_modifiers, (buf: *mut u8, cmod: *const c_void, multi_mods: *mut bool) -> usize, couc::add_win_cmd_modifiers(buf, cmod, multi_mods));
    cmp_e!(reovim_upcall_feat_cmp_cmdcomplete_str_to_type, (s: *const u8) -> i32, couc::cmdcomplete_str_to_type(s));
    cmp_e!(reovim_upcall_feat_cmp_cmdcomplete_type_to_str, (expand: i32, compl_arg: *const u8) -> *mut u8, couc::cmdcomplete_type_to_str(expand, compl_arg));
    cmp_e!(reovim_upcall_feat_cmp_do_ucmd, (eap: *mut c_void, preview: bool) -> i32, couc::do_ucmd(eap, preview));
    cmp_e!(reovim_upcall_feat_cmp_find_ucmd, (eap: *mut c_void, p: *mut u8, full: *mut i32, xp: *mut c_void, complp: *mut i32) -> *mut u8, couc::find_ucmd(eap, p, full, xp, complp));
    cmp_e!(reovim_upcall_feat_cmp_parse_compl_arg, (value: *const u8, vallen: i32, complp: *mut i32, argt: *mut u32, compl_arg: *mut *mut u8) -> i32, couc::parse_compl_arg(value, vallen, complp, argt, compl_arg));
    cmp_e!(reovim_upcall_feat_cmp_set_context_in_user_cmd, (xp: *mut c_void, arg: *const u8) -> *const u8, couc::set_context_in_user_cmd(xp, arg));
    cmp_e!(reovim_upcall_feat_cmp_set_context_in_user_cmdarg, (cmd: *const u8, arg: *const u8, argt: u32, context: i32, xp: *mut c_void, forceit: bool) -> *const u8, couc::set_context_in_user_cmdarg(cmd, arg, argt, context, xp, forceit));
    cmp_e!(reovim_upcall_feat_cmp_uc_mods, (buf: *mut u8, cmod: *const c_void, quote: bool) -> usize, couc::uc_mods(buf, cmod, quote));
    cmp_e!(reovim_upcall_feat_cmp_uc_split_args_iter, (arg: *const u8, arglen: usize, end: *mut usize, buf: *mut u8, len: *mut usize) -> bool, couc::uc_split_args_iter(arg, arglen, end, buf, len));

    // Table entry shims for eval_funcs.rs & options_table.rs:
    cmp_e!(reovim_upcall_feat_cmp_f_getcmdcomplpat, (a: *mut Value, r: *mut Value, d: EvalFuncData), cog::f_getcmdcomplpat(a, r, d));
    cmp_e!(reovim_upcall_feat_cmp_f_getcmdcompltype, (a: *mut Value, r: *mut Value, d: EvalFuncData), cog::f_getcmdcompltype(a, r, d));
    cmp_e!(reovim_upcall_feat_cmp_f_getcmdline, (a: *mut Value, r: *mut Value, d: EvalFuncData), cog::f_getcmdline(a, r, d));
    cmp_e!(reovim_upcall_feat_cmp_f_getcmdpos, (a: *mut Value, r: *mut Value, d: EvalFuncData), cog::f_getcmdpos(a, r, d));
    cmp_e!(reovim_upcall_feat_cmp_f_getcmdprompt, (a: *mut Value, r: *mut Value, d: EvalFuncData), cog::f_getcmdprompt(a, r, d));
    cmp_e!(reovim_upcall_feat_cmp_f_getcmdscreenpos, (a: *mut Value, r: *mut Value, d: EvalFuncData), cog::f_getcmdscreenpos(a, r, d));
    cmp_e!(reovim_upcall_feat_cmp_f_getcmdtype, (a: *mut Value, r: *mut Value, d: EvalFuncData), cog::f_getcmdtype(a, r, d));
    cmp_e!(reovim_upcall_feat_cmp_f_setcmdline, (a: *mut Value, r: *mut Value, d: EvalFuncData), cog::f_setcmdline(a, r, d));
    cmp_e!(reovim_upcall_feat_cmp_f_setcmdpos, (a: *mut Value, r: *mut Value, d: EvalFuncData), cog::f_setcmdpos(a, r, d));
    cmp_e!(reovim_upcall_feat_cmp_f_wildtrigger, (a: *mut Value, r: *mut Value, d: EvalFuncData), cog::f_wildtrigger(a, r, d));
    cmp_e!(reovim_upcall_feat_cmp_f_cmdcomplete_info, (a: *mut Value, r: *mut Value, d: EvalFuncData), cor::f_cmdcomplete_info(a, r, d));
    cmp_e!(reovim_upcall_feat_cmp_f_getcompletion, (a: *mut Value, r: *mut Value, d: EvalFuncData), cor::f_getcompletion(a, r, d));
    cmp_e!(reovim_upcall_feat_cmp_f_getcompletiontype, (a: *mut Value, r: *mut Value, d: EvalFuncData), cor::f_getcompletiontype(a, r, d));
    cmp_e!(reovim_upcall_feat_cmp_did_set_cedit, (args: *mut c_void) -> *const u8, cog::did_set_cedit(args.cast()));
    cmp_e!(reovim_upcall_feat_cmp_expand_user_command_name, (index: i32) -> *mut u8, crate::completion::registry::reovim_expand_user_command_name(index));
    cmp_e!(reovim_upcall_feat_cmp_get_user_command_name, (index: i32, kind: i32) -> *mut u8, crate::completion::registry::reovim_get_user_command_name(index, kind));
    cmp_e!(reovim_upcall_feat_cmp_free_ucmd, (command: *mut c_void), crate::completion::registry::reovim_free_ucmd(command.cast()));
    cmp_e!(reovim_upcall_feat_cmp_uc_add_command, (name: *const u8, name_length: usize, replacement: *const u8, flags: u32, default: i64, local_flags: i32, completion: i32, completion_argument: *mut u8, completion_reference: i32, preview_reference: i32, address: i32, lua_reference: i32, native_reference: i32, force: bool) -> i32, crate::completion::registry::reovim_uc_add_command(name, name_length, replacement, flags, default, local_flags, completion, completion_argument, completion_reference, preview_reference, address, lua_reference, native_reference, force));
    cmp_e!(reovim_upcall_feat_cmp_uc_nargs_upper_bound, (arg: *const u8, arglen: usize) -> usize, couc::uc_nargs_upper_bound(arg, arglen));
    cmp_e!(reovim_upcall_feat_cmp_uc_validate_name, (name: *mut u8) -> *mut u8, cou::reovim_uc_validate_name(name));
    cmp_e!(reovim_upcall_feat_cmp_parse_addr_type_arg, (value: *mut u8, length: i32, address: *mut i32) -> i32, crate::completion::attributes::reovim_parse_addr_type_arg(value, length, address));
    cmp_e!(reovim_upcall_feat_cmp_commands_array, (buffer: *mut c_void, arena: *mut c_void) -> crate::script::api_object::ApiDict, crate::completion::metadata::reovim_commands_array(buffer, arena));
    cmp_e!(reovim_upcall_feat_cmp_ucmds_ptr, () -> *mut crate::garray::GArray, &raw mut couc::ucmds);
}

#[unsafe(export_name = "reovim_upcall_l2_fold_method_expr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fold_method_expr(
    w: *mut core::ffi::c_void,
) -> bool {
    unsafe {
        crate::fold::reovim_fold_method_expr(w, &raw const crate::fold::retired::reovim_fold_host)
    }
}
#[unsafe(export_name = "reovim_upcall_l2_fold_method_indent")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fold_method_indent(
    w: *mut core::ffi::c_void,
) -> bool {
    unsafe {
        crate::fold::reovim_fold_method_indent(w, &raw const crate::fold::retired::reovim_fold_host)
    }
}
#[unsafe(export_name = "reovim_upcall_l2_fold_method_marker")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fold_method_marker(
    w: *mut core::ffi::c_void,
) -> bool {
    unsafe {
        crate::fold::reovim_fold_method_marker(w, &raw const crate::fold::retired::reovim_fold_host)
    }
}
#[unsafe(export_name = "reovim_upcall_l2_fold_method_diff")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fold_method_diff(
    w: *mut core::ffi::c_void,
) -> bool {
    unsafe {
        crate::fold::reovim_fold_method_diff(w, &raw const crate::fold::retired::reovim_fold_host)
    }
}
#[unsafe(export_name = "reovim_upcall_l2_fold_method_syntax")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fold_method_syntax(
    w: *mut core::ffi::c_void,
) -> bool {
    unsafe {
        crate::fold::reovim_fold_method_syntax(w, &raw const crate::fold::retired::reovim_fold_host)
    }
}
#[unsafe(export_name = "reovim_upcall_l2_fold_update_all")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fold_update_all(w: *mut core::ffi::c_void) {
    unsafe {
        crate::fold::reovim_fold_update_all(
            w,
            &raw const crate::fold::retired::reovim_fold_mutation_host,
        )
    }
}
#[unsafe(export_name = "reovim_upcall_l2_fold_new_level")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fold_new_level() {
    unsafe {
        crate::fold::reovim_fold_new_level(&raw const crate::fold::retired::reovim_fold_query_host)
    }
}
#[unsafe(export_name = "reovim_upcall_l2_fold_deepest_window")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fold_deepest_window(
    w: *mut core::ffi::c_void,
) -> i32 {
    unsafe {
        crate::fold::reovim_fold_deepest_window(
            w,
            crate::fold::retired::reovim_fold_query_host.control(),
        )
    }
}
#[unsafe(export_name = "reovim_upcall_l2_fold_delete_tree")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fold_delete_tree(
    b: *mut core::ffi::c_void,
    folds: *mut crate::garray::GArray,
) {
    unsafe {
        crate::fold::reovim_fold_delete_tree(
            b,
            folds,
            &raw const crate::fold::retired::reovim_fold_host,
        )
    }
}
#[unsafe(export_name = "reovim_upcall_l2_fold_copy_state")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fold_copy_state(
    old: *mut core::ffi::c_void,
    new: *mut core::ffi::c_void,
) {
    unsafe {
        crate::fold::reovim_fold_copy_state(
            old,
            new,
            &raw const crate::fold::retired::reovim_fold_host,
        )
    }
}
#[unsafe(export_name = "reovim_upcall_l2_fold_init")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fold_init(w: *mut core::ffi::c_void) {
    unsafe { crate::fold::reovim_fold_init(w, &raw const crate::fold::retired::reovim_fold_host) }
}
#[unsafe(export_name = "reovim_upcall_l2_fold_clear")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fold_clear(w: *mut core::ffi::c_void) {
    unsafe { crate::fold::reovim_fold_clear(w, &raw const crate::fold::retired::reovim_fold_host) }
}
#[unsafe(export_name = "reovim_upcall_l2_fold_clone")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fold_clone(
    source: *mut crate::garray::GArray,
    target: *mut crate::garray::GArray,
) {
    unsafe {
        crate::fold::reovim_fold_clone(
            source,
            target,
            &raw const crate::fold::retired::reovim_fold_host,
        )
    }
}
#[unsafe(export_name = "reovim_upcall_l2_has_folding")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_has_folding(
    w: *mut core::ffi::c_void,
    line: i32,
    first: *mut i32,
    last: *mut i32,
) -> bool {
    unsafe { crate::fold::retired::entry_hasFolding(w, line, first, last) }
}
#[unsafe(export_name = "reovim_upcall_feat_fold_has_any_folding")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_fold_has_any_folding(
    win: *mut core::ffi::c_void,
) -> i32 {
    unsafe { crate::fold::retired::entry_hasAnyFolding(win) }
}
#[unsafe(export_name = "reovim_upcall_feat_fold_has_folding")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_fold_has_folding(
    win: *mut core::ffi::c_void,
    line: i32,
    first: *mut i32,
    last: *mut i32,
) -> bool {
    unsafe { crate::fold::retired::entry_hasFolding(win, line, first, last) }
}
#[unsafe(export_name = "reovim_upcall_feat_fold_has_folding_win")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_fold_has_folding_win(
    win: *mut core::ffi::c_void,
    line: i32,
    first: *mut i32,
    last: *mut i32,
    cache: bool,
    info: *mut core::ffi::c_void,
) -> bool {
    unsafe { crate::fold::retired::entry_hasFoldingWin(win, line, first, last, cache, info.cast()) }
}
#[unsafe(export_name = "reovim_upcall_feat_fold_find_wl_entry")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_fold_find_wl_entry(
    win: *mut core::ffi::c_void,
    line: i32,
) -> i32 {
    unsafe { crate::fold::retired::entry_find_wl_entry(win, line) }
}
#[unsafe(export_name = "reovim_upcall_feat_fold_update")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_fold_update(
    win: *mut core::ffi::c_void,
    top: i32,
    bottom: i32,
) {
    unsafe { crate::fold::retired::entry_foldUpdate(win, top, bottom) }
}
#[unsafe(export_name = "reovim_upcall_feat_fold_update_all")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_fold_update_all(win: *mut core::ffi::c_void) {
    unsafe { crate::fold::retired::entry_foldUpdateAll(win) }
}
#[unsafe(export_name = "reovim_upcall_feat_fold_open_cursor")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_fold_open_cursor() {
    unsafe { crate::fold::retired::entry_foldOpenCursor() }
}
#[unsafe(export_name = "reovim_upcall_feat_fold_method_manual")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_fold_method_manual(
    win: *mut core::ffi::c_void,
) -> bool {
    unsafe {
        crate::fold::reovim_fold_method_manual(
            win,
            &raw const crate::fold::retired::reovim_fold_host,
        )
    }
}

#[unsafe(export_name = "reovim_upcall_l4e_aborting")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_aborting() -> bool {
    unsafe { crate::ex_eval::retired::c_aborting() }
}
#[unsafe(export_name = "reovim_upcall_l4e_should_abort")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_should_abort(ret: i32) -> bool {
    unsafe { crate::ex_eval::retired::c_should_abort(ret) }
}
#[unsafe(export_name = "reovim_upcall_l4e_cause_errthrow")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_cause_errthrow(
    mesg: *const u8,
    multiline: bool,
    severe: bool,
    ignore: bool,
    suppress: *mut bool,
) -> bool {
    unsafe {
        crate::ex_eval::pending::reovim_cause_errthrow(
            mesg,
            multiline,
            severe,
            ignore,
            suppress,
            &raw const crate::ex_eval::retired::reovim_ex_pending_host,
        )
    }
}
#[unsafe(export_name = "reovim_upcall_l4e_enter_cleanup")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_enter_cleanup(csp: *mut core::ffi::c_void) {
    unsafe {
        crate::ex_eval::cleanup::reovim_enter_cleanup(
            csp.cast(),
            &raw const crate::ex_eval::retired::reovim_ex_cleanup_host,
        )
    }
}
#[unsafe(export_name = "reovim_upcall_l4e_leave_cleanup")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_leave_cleanup(csp: *mut core::ffi::c_void) {
    unsafe {
        crate::ex_eval::cleanup::reovim_leave_cleanup(
            csp.cast(),
            &raw const crate::ex_eval::retired::reovim_ex_cleanup_host,
        )
    }
}
#[unsafe(export_name = "reovim_upcall_feat_ex_aborting")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_ex_aborting() -> bool {
    // SAFETY: Same contract as `ex_eval::aborting`; no arguments.
    unsafe { crate::ex_eval::aborting() }
}
#[unsafe(export_name = "reovim_upcall_feat_ex_discard_current_exception")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_ex_discard_current_exception() {
    unsafe { crate::ex_eval::retired::c_discard_current_exception() }
}
#[unsafe(export_name = "reovim_upcall_feat_ex_aborted_in_try")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_ex_aborted_in_try() -> bool {
    unsafe { crate::ex_eval::retired::c_aborted_in_try() }
}
#[unsafe(export_name = "reovim_upcall_feat_ex_exception_state_save")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_ex_exception_state_save(
    estate: *mut core::ffi::c_void,
) {
    unsafe { crate::ex_eval::retired::c_exception_state_save(estate.cast()) }
}
#[unsafe(export_name = "reovim_upcall_feat_ex_exception_state_clear")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_ex_exception_state_clear() {
    unsafe { crate::ex_eval::retired::c_exception_state_clear() }
}
#[unsafe(export_name = "reovim_upcall_feat_ex_exception_state_restore")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_ex_exception_state_restore(
    estate: *mut core::ffi::c_void,
) {
    unsafe { crate::ex_eval::retired::c_exception_state_restore(estate.cast()) }
}
#[unsafe(export_name = "reovim_upcall_feat_ex_update_force_abort")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_ex_update_force_abort() {
    unsafe { crate::ex_eval::retired::c_update_force_abort() }
}
#[unsafe(export_name = "reovim_upcall_feat_ex_report_make_pending")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_ex_report_make_pending(
    pending: i32,
    value: *mut core::ffi::c_void,
) {
    unsafe { crate::ex_eval::retired::c_report_make_pending(pending, value) }
}
#[unsafe(export_name = "reovim_upcall_feat_ex_cleanup_conditionals")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_ex_cleanup_conditionals(
    stack: *mut core::ffi::c_void,
    searched: i32,
    inclusive: i32,
) -> i32 {
    unsafe {
        crate::ex_eval::cleanup::reovim_cleanup_conditionals(
            stack.cast(),
            searched,
            inclusive,
            &raw const crate::ex_eval::retired::reovim_ex_cleanup_host,
        )
    }
}
#[unsafe(export_name = "reovim_upcall_feat_ex_cstack_index")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_ex_cstack_index(
    stack: *const core::ffi::c_void,
) -> i32 {
    unsafe { (*stack.cast::<crate::ex_eval::cleanup::ConditionalStack>()).index }
}
#[unsafe(export_name = "reovim_upcall_feat_ex_finish_cstack")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_ex_finish_cstack(
    stack: *mut core::ffi::c_void,
) -> bool {
    unsafe {
        let stack = stack.cast::<crate::ex_eval::cleanup::ConditionalStack>();
        let host = &crate::ex_eval::retired::reovim_ex_cleanup_host;
        let index = crate::ex_eval::cleanup::reovim_cleanup_conditionals(stack, 0, 1, host);
        if index >= 0 {
            (*stack).pending[index as usize] = 32;
            crate::ex_eval::pending::reovim_report_make_pending(
                32,
                core::ptr::null_mut(),
                host.pending(),
            );
            true
        } else {
            false
        }
    }
}

#[unsafe(export_name = "reovim_upcall_l3_profile_setlimit")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_profile_setlimit(msec: i64) -> u64 {
    unsafe { crate::profile::reovim_profile_setlimit(msec, crate::os_time::reovim_os_hrtime) }
}
#[unsafe(export_name = "reovim_upcall_l3_profile_passed_limit")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_profile_passed_limit(tm: u64) -> bool {
    unsafe { crate::profile::reovim_profile_passed_limit(tm, crate::os_time::reovim_os_hrtime) }
}
#[unsafe(export_name = "reovim_upcall_l4e_profile_dump")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_profile_dump() {
    unsafe { crate::profile_retired::profile_dump() }
}
#[unsafe(export_name = "reovim_upcall_l4e_time_finish")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_time_finish() {
    unsafe { crate::profile::time_finish() }
}
#[unsafe(export_name = "reovim_upcall_l4e_profile_passed_limit")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_profile_passed_limit(a: u64) -> bool {
    unsafe { crate::profile_retired::profile_passed_limit(a) }
}
#[unsafe(export_name = "reovim_upcall_l4e_profile_passed_limit_clk")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_profile_passed_limit_clk(
    a: u64,
    b: unsafe extern "C" fn() -> u64,
) -> bool {
    unsafe { crate::profile::reovim_profile_passed_limit(a, b) }
}
#[unsafe(export_name = "reovim_upcall_l4e_profile_setlimit")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_profile_setlimit(
    a: i64,
    b: unsafe extern "C" fn() -> u64,
) -> u64 {
    unsafe { crate::profile::reovim_profile_setlimit(a, b) }
}
#[unsafe(export_name = "reovim_upcall_l4e_profile_msg")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_profile_msg(
    a: u64,
    b: *mut u8,
    c: usize,
) -> *const u8 {
    unsafe { crate::profile::reovim_profile_msg(a, b, c) }
}
#[unsafe(export_name = "reovim_upcall_l4e_profile_divide")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_profile_divide(a: u64, b: i32) -> u64 {
    crate::profile::reovim_profile_divide(a, b)
}
#[unsafe(export_name = "reovim_upcall_feat_prof_time_msg")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_time_msg(
    mesg: *const u8,
    start: *const core::ffi::c_void,
) {
    unsafe { crate::profile_retired::time_msg(mesg, start.cast()) }
}
#[unsafe(export_name = "reovim_upcall_feat_prof_startup_message")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_startup_message(
    mesg: *const u8,
    start: *const core::ffi::c_void,
) {
    unsafe {
        crate::profile::reovim_startup_message(
            mesg,
            start.cast(),
            (&raw const crate::profile_retired::reovim_startup_host).cast(),
        )
    }
}
#[unsafe(export_name = "reovim_upcall_feat_prof_reset")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_reset() {
    unsafe { crate::profile_retired::profile_reset() }
}
#[unsafe(export_name = "reovim_upcall_feat_prof_script_line_start")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_script_line_start() {
    unsafe { crate::profile::script_line_start() }
}
#[unsafe(export_name = "reovim_upcall_feat_prof_script_line_end")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_script_line_end() {
    unsafe { crate::profile::script_line_end() }
}
#[unsafe(export_name = "reovim_upcall_feat_prof_child_enter")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_child_enter(time: *mut u64) {
    unsafe { crate::profile::prof_child_enter(time) }
}
#[unsafe(export_name = "reovim_upcall_feat_prof_child_exit")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_child_exit(time: *mut u64) {
    unsafe { crate::profile::prof_child_exit(time) }
}
#[unsafe(export_name = "reovim_upcall_feat_prof_init")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_init(item: *mut core::ffi::c_void) {
    unsafe { crate::profile::profile_init(item.cast()) }
}
#[unsafe(export_name = "reovim_upcall_feat_prof_start")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_start() -> u64 {
    unsafe { crate::profile_retired::profile_start() }
}
#[unsafe(export_name = "reovim_upcall_feat_prof_end")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_end(start: u64) -> u64 {
    unsafe { crate::profile_retired::profile_end(start) }
}
#[unsafe(export_name = "reovim_upcall_feat_prof_sub_wait")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_sub_wait(wait: u64, elapsed: u64) -> u64 {
    unsafe { crate::profile_retired::profile_sub_wait(wait, elapsed) }
}
#[unsafe(export_name = "reovim_upcall_feat_prof_add")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_add(total: u64, elapsed: u64) -> u64 {
    crate::profile::reovim_profile_add(total, elapsed)
}
#[unsafe(export_name = "reovim_upcall_feat_prof_self")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_self(
    own: u64,
    elapsed: u64,
    children: u64,
) -> u64 {
    crate::profile::reovim_profile_self(own, elapsed, children)
}
#[unsafe(export_name = "reovim_upcall_feat_prof_time_pop")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_time_pop(relative: u64) {
    unsafe { crate::profile_retired::time_pop(relative) }
}
#[unsafe(export_name = "reovim_upcall_l4e_prof_child_enter")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_prof_child_enter(a: *mut u64) {
    unsafe { crate::profile_retired::prof_child_enter(a) }
}
#[unsafe(export_name = "reovim_upcall_l4e_prof_child_exit")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_prof_child_exit(a: *mut u64) {
    unsafe { crate::profile_retired::prof_child_exit(a) }
}
#[unsafe(export_name = "reovim_upcall_l4e_time_msg")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_time_msg(a: *const u8, b: *const u64) {
    unsafe { crate::profile_retired::time_msg(a, b) }
}
#[unsafe(export_name = "reovim_upcall_l4e_time_init")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_time_init(a: *const u8, b: *const u8) {
    unsafe { crate::profile_retired::time_init(a, b) }
}
#[unsafe(export_name = "reovim_upcall_l4e_time_start")]
pub unsafe extern "C-unwind" fn reovim_upcall_l4e_time_start(a: *const u8) {
    unsafe { crate::profile_retired::time_start(a) }
}
#[unsafe(export_name = "reovim_upcall_feat_prof_time_push")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_prof_time_push(
    relative: *mut u64,
    start: *mut u64,
) {
    unsafe { crate::profile_retired::time_push(relative, start) }
}

#[cfg(unix)]
use crate::os_pty as pty_impl;
#[cfg(windows)]
use crate::os_win_pty as pty_impl;

#[unsafe(export_name = "reovim_upcall_feat_pty_proc_spawn")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_pty_proc_spawn(
    ptyproc: *mut core::ffi::c_void,
) -> i32 {
    unsafe { pty_impl::pty_proc_spawn(ptyproc) }
}
#[unsafe(export_name = "reovim_upcall_feat_pty_proc_tty_name")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_pty_proc_tty_name(
    ptyproc: *mut core::ffi::c_void,
) -> *const u8 {
    unsafe { pty_impl::pty_proc_tty_name(ptyproc) }
}
#[unsafe(export_name = "reovim_upcall_feat_pty_proc_resize")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_pty_proc_resize(
    ptyproc: *mut core::ffi::c_void,
    width: u16,
    height: u16,
) {
    unsafe { pty_impl::pty_proc_resize(ptyproc, width, height) }
}
#[unsafe(export_name = "reovim_upcall_feat_pty_proc_resume")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_pty_proc_resume(
    ptyproc: *mut core::ffi::c_void,
) {
    unsafe { pty_impl::pty_proc_resume(ptyproc) }
}
#[unsafe(export_name = "reovim_upcall_feat_pty_proc_flush_master")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_pty_proc_flush_master(
    ptyproc: *mut core::ffi::c_void,
) {
    unsafe { pty_impl::pty_proc_flush_master(ptyproc) }
}
#[unsafe(export_name = "reovim_upcall_feat_pty_proc_close")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_pty_proc_close(ptyproc: *mut core::ffi::c_void) {
    unsafe { pty_impl::pty_proc_close(ptyproc) }
}
#[unsafe(export_name = "reovim_upcall_feat_pty_proc_close_master")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_pty_proc_close_master(
    ptyproc: *mut core::ffi::c_void,
) {
    unsafe { pty_impl::pty_proc_close_master(ptyproc) }
}
#[unsafe(export_name = "reovim_upcall_feat_pty_proc_teardown")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_pty_proc_teardown(
    loop_: *mut core::ffi::c_void,
) {
    unsafe { pty_impl::pty_proc_teardown(loop_) }
}
#[cfg(unix)]
#[unsafe(export_name = "reovim_upcall_feat_pty_proc_init")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_pty_proc_init(
    out: *mut core::ffi::c_void,
    loop_: *mut core::ffi::c_void,
    data: *mut core::ffi::c_void,
) {
    #[cfg(unix)]
    // SAFETY: Same contract as `reovim_pty_proc_init`; the arguments pass through unchanged.
    unsafe {
        crate::os_pty::reovim_pty_proc_init(out, loop_, data);
    }
    #[cfg(windows)]
    // SAFETY: Same contract as `reovim_pty_proc_init`; the arguments pass through unchanged.
    unsafe {
        crate::os_win_pty::process::reovim_pty_proc_init(out, loop_, data);
    }
}
#[unsafe(export_name = "reovim_upcall_feat_handle_pty_child_signal")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_handle_pty_child_signal(
    handle: *mut core::ffi::c_void,
    signal: i32,
) {
    unsafe { crate::os_pty::handle_pty_child_signal(handle, signal) }
}
#[cfg(windows)]
#[unsafe(export_name = "reovim_upcall_feat_handle_win_pty_connect_complete")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_handle_win_pty_connect_complete(
    req: *mut core::ffi::c_void,
    status: i32,
) {
    unsafe { crate::os_win_pty::handle_win_pty_connect_complete(req, status) }
}

#[unsafe(export_name = "reovim_upcall_feat_os_libcall")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_os_libcall(
    libname: *const u8,
    funcname: *const u8,
    argv: *const u8,
    argi: i32,
    str_out: *mut *mut u8,
    int_out: *mut i32,
) -> bool {
    unsafe { crate::os_libcall::entry_os_libcall(libname, funcname, argv, argi, str_out, int_out) }
}
#[unsafe(export_name = "reovim_upcall_feat_os_get_total_mem_kib")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_os_get_total_mem_kib() -> u64 {
    unsafe { crate::os_libcall::entry_os_get_total_mem_kib() }
}
#[unsafe(export_name = "reovim_upcall_feat_os_proc_children")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_os_proc_children(
    pid: i32,
    out: *mut *mut i32,
    count: *mut usize,
) -> i32 {
    unsafe { crate::os_proc::os_proc_children(pid, out, count) }
}
#[unsafe(export_name = "reovim_upcall_feat_os_proc_running")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_os_proc_running(pid: i32) -> bool {
    unsafe { crate::os_proc::os_proc_running(pid) }
}
#[unsafe(export_name = "reovim_upcall_feat_os_proc_tree_kill")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_os_proc_tree_kill(pid: i32, sig: i32) -> bool {
    unsafe { crate::os_proc::os_proc_tree_kill(pid, sig) }
}
#[cfg(windows)]
#[unsafe(export_name = "reovim_upcall_feat_os_proc_info")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_os_proc_info(
    pid: i32,
    arena: *mut reovim_state::allocation::Arena,
) -> reovim_state::script::api_object::ApiDict {
    unsafe { crate::os_proc::os_proc_info(pid, arena) }
}
#[unsafe(export_name = "reovim_upcall_feat_os_signal_init")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_os_signal_init() {
    unsafe { crate::os_signal::reovim_signal_init() }
}
#[unsafe(export_name = "reovim_upcall_feat_os_signal_teardown")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_os_signal_teardown() {
    unsafe { crate::os_signal::reovim_signal_teardown() }
}
#[unsafe(export_name = "reovim_upcall_feat_os_signal_stop")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_os_signal_stop() {
    unsafe { crate::os_signal::signal_stop() }
}
#[unsafe(export_name = "reovim_upcall_feat_os_signal_reject_deadly")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_os_signal_reject_deadly() {
    crate::os_signal::reovim_signal_reject_deadly()
}
#[unsafe(export_name = "reovim_upcall_feat_os_signal_accept_deadly")]
pub unsafe extern "C-unwind" fn reovim_upcall_feat_os_signal_accept_deadly() {
    crate::os_signal::reovim_signal_accept_deadly()
}
