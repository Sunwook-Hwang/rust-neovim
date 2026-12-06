//! Startup and teardown controllers preserve Native service and ownership order.
use super::*;
use crate::typed_refs::{BufferRef, buf};
macro_rules! startup {
    ($name:ident,($($arg:ident:$typ:ty),*),$h:ident,$body:block)=>{
        pub extern "C" fn $name($($arg:$typ,)*) {
            // SAFETY: Startup/teardown controllers run on the main thread against the process-lifetime `OptionHost`.
            unsafe {let $h=&super::retired::REOVIM_OPTION_HOST.0;$body}
        }
    };
}
startup!(reovim_set_init_1,(clean:bool),h,{
    super::option_retired::langmap_init();
    lifecycle::reovim_own_hidden_defaults();
    initial::reovim_set_init_default_shell();
    initial::reovim_set_init_default_backupskip();
    initial::reovim_set_init_default_cdpath();
    let indices = super::option_retired::STARTUP_INDICES.as_ptr();
    let buffer_sentinels = super::option_retired::STARTUP_SENTINELS.as_ptr();
    let backup=crate::environment::stdpaths::entry_stdpaths_user_state_subpath(c"backup".as_ptr().cast(),2,true);let length=bytes(backup).len();
    let backup=crate::allocation::xrealloc(backup.cast(),length+3).cast::<u8>();
    ptr::copy(backup,backup.add(2),length+1);ptr::copy_nonoverlapping(b".,".as_ptr(),backup,2);
    lifecycle::reovim_set_string_default(*indices,backup,true);
    for (slot,name) in [(1,c"view"),(2,c"swap"),(3,c"undo")] {
        let value=crate::environment::stdpaths::entry_stdpaths_user_state_subpath(name.as_ptr().cast(),2,true);
        lifecycle::reovim_set_string_default(*indices.add(slot),value,true);
    }
    let runtime=crate::upcalls_l4_eval::reovim_upcall_l4e_runtimepath_default(clean);
    if !runtime.is_null() {
        lifecycle::reovim_set_string_default(*indices.add(4),runtime,true);
        lifecycle::reovim_set_string_default(*indices.add(5),runtime,false);
    }
    reovim_set_options_default(0,h);
    let w=&*h.windows();
    let cur_buf = BufferRef::from_raw_unchecked(*w.current_buf());
    cur_buf.write(buf::INITIALIZED, true);
    for index in 0..3 {*cur_buf.raw_field::<i32>(*buffer_sentinels.add(index)) = -1;}
    cur_buf.write(buf::UNDOLEVELS, -123456);
    reovim_check_buf_options(*w.current_buf(),h);
    lifecycle::reovim_check_win_options(*w.current_win());
    reovim_check_options(h);
    crate::value::window::reovim_last_status(false,h.windows());
    reovim_didset_options(h);
    crate::upcalls_l3::reovim_upcall_l3_spell_table_init();
    initial::reovim_set_init_expand_env();
    if crate::environment::access::reovim_os_env_exists(c"NVIM_NOTTYFAST".as_ptr().cast(),false) {
        reovim_set_option_value_give_err(*indices.add(6),OptionValue{kind:0,data:OptionData{boolean:0}},0,h);
    }
    crate::upcalls_l2_storage::reovim_upcall_l2s_change_save_format(*w.current_buf());
    if crate::environment::access::reovim_os_env_exists(c"MLTERM".as_ptr().cast(),false) {
        reovim_set_option_value_give_err(*indices.add(7),OptionValue{kind:0,data:OptionData{boolean:1}},0,h);
    }
    reovim_didset_options2(h);
    crate::environment::locale::lang_init();
    initial::reovim_set_init_fenc_default();
    // init_gettext_codeset: a `NULL` host entry (HAVE_WORKING_LIBINTL is unset).
    initial::reovim_set_helplang_default(crate::environment::locale::get_mess_lang());
});
startup!(reovim_set_init_2,(headless:bool),h,{
    let _=headless;
    // ILOG("startup runtimepath/packpath value: %s", p_rtp): empty without NVIM_LOG_DEBUG.
    if !lifecycle::reovim_option_was_set(super::SCROLL_INDEX) {reovim_set_option_default(super::SCROLL_INDEX,2,h);}
    crate::upcalls_l6_screen::reovim_upcall_l6s_comp_col();
    let index=super::option_retired::STARTUP_INDICES[8];
    let window_value = (&raw mut crate::startup::globals_retired::p_window).cast::<i64>();
    if !lifecycle::reovim_option_was_set(index) {*window_value= *(*h.windows()).rows() as i64-1;}
    lifecycle::reovim_change_option_default(index,OptionValue{kind:1,data:OptionData{number: *(*h.windows()).rows() as i64-1}});
});
startup!(reovim_set_init_3, (), h, {
    crate::upcalls_l5_cursor::reovim_upcall_l5c_parse_shape_opt(2);
    let redir = super::option_retired::STARTUP_INDICES[10];
    let pipe = super::option_retired::STARTUP_INDICES[9];
    let do_redir = !lifecycle::reovim_option_was_set(redir);
    let do_pipe = !lifecycle::reovim_option_was_set(pipe);
    let mut length = 0;
    let shell_ptr = *(&raw mut crate::startup::globals_retired::p_sh).cast::<*mut u8>();
    let tail = crate::paths::retired::entry_invocation_path_tail(shell_ptr, &mut length);
    let shell = duplicate_option_text(h, core::slice::from_raw_parts(tail, length));
    let csh = crate::paths::retired::entry_path_fnamecmp(shell, c"csh".as_ptr().cast()) == 0
        || crate::paths::retired::entry_path_fnamecmp(shell, c"tcsh".as_ptr().cast()) == 0;
    let known = !csh
        && [
            c"sh",
            c"ksh",
            c"mksh",
            c"pdksh",
            c"zsh",
            c"zsh-beta",
            c"bash",
            c"fish",
            c"ash",
            c"dash",
        ]
        .iter()
        .any(|name| crate::paths::retired::entry_path_fnamecmp(shell, name.as_ptr().cast()) == 0);
    if csh || known {
        for (index, enabled, text) in [
            (pipe, do_pipe, if csh { c"|& tee" } else { c"2>&1| tee" }),
            (redir, do_redir, if csh { c">&" } else { c">%s 2>&1" }),
        ] {
            if enabled {
                let value = OptionValue {
                    kind: 2,
                    data: OptionData {
                        string: OptionString {
                            data: text.as_ptr().cast_mut().cast(),
                            size: text.to_bytes().len(),
                        },
                    },
                };
                reovim_set_option_direct(index, value, 0, crate::options::NO_SCRIPT_ID, h);
                lifecycle::reovim_change_option_default(index, reovim_optval_copy(value, h));
            }
        }
    }
    crate::allocation::xfree(shell.cast());
    if (*h.windows()).buffer_empty(*(*h.windows()).current_buf())
        && lifecycle::reovim_option_was_set(super::FILEFORMATS_INDEX)
    {
        reovim_set_fileformat(reovim_default_fileformat(), 2);
    }
    lifecycle::reovim_set_title_defaults();
});
startup!(reovim_free_all_options, (), h, {
    for index in 0..super::OPTION_COUNT as i32 {
        let hidden = lifecycle::reovim_is_option_hidden(index);
        if if reovim_option_is_global_only(index, h) || hidden {
            !hidden
        } else {
            !reovim_option_is_window_local(index, h)
        } {
            let variable =
                load::<*mut c_void>(lifecycle::reovim_get_option(index), super::OPTION_VAR);
            reovim_optval_free(reovim_optval_from_varp(index, variable, h), h);
        }
        if lifecycle::default_is_owned(index) {
            reovim_optval_free(
                load(lifecycle::reovim_get_option(index), super::OPTION_DEFAULT),
                h,
            );
        }
    }
    // Only `free_all_options` (EXITFREE) calls this; the host entries were NULL otherwise.
    #[cfg(feature = "exitfree")]
    {
        super::option_retired::free_operatorfunc_option();
        super::option_retired::free_tagfunc_option();
        super::option_retired::free_findfunc_option();
    }
    let clear_strings = super::option_retired::STARTUP_CLEAR_STRINGS.0.as_ptr();
    for index in 0..3 {
        let slot = *clear_strings.add(index);
        crate::allocation::xfree((*slot).cast());
        *slot = ptr::null_mut();
    }
});
