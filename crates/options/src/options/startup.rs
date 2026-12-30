//! Startup and teardown controllers preserve Native service and ownership order.
use super::*;
use crate::environment::stdpaths::user_state_subpath;
use crate::typed_refs::buf;
pub extern "C" fn reovim_set_init_1(clean: bool) {
    super::option_retired::langmap_init();
    lifecycle::own_hidden_defaults();
    initial::reovim_set_init_default_shell();
    initial::reovim_set_init_default_backupskip();
    initial::reovim_set_init_default_cdpath();
    let indices = &super::option_retired::STARTUP_INDICES;
    let backup = [b".,", user_state_subpath(c"backup", 2, true).as_slice()].concat();
    lifecycle::change_option_default(indices[0], DefaultValue::Text(OptionText::copy_of(&backup)));
    for (slot, name) in [(1, c"view"), (2, c"swap"), (3, c"undo")] {
        let value = user_state_subpath(name, 2, true);
        lifecycle::change_option_default(
            indices[slot],
            DefaultValue::Text(OptionText::copy_of(&value)),
        );
    }
    let runtime = crate::upcalls_l4_eval::reovim_upcall_l4e_runtimepath_default(clean);
    if let Some(runtime) = runtime {
        lifecycle::change_option_default(
            indices[5],
            DefaultValue::Text(OptionText::copy_of(&runtime)),
        );
        lifecycle::change_option_default(
            indices[4],
            DefaultValue::Text(OptionText::copy_of(&runtime)),
        );
    }
    reovim_set_options_default(0);
    if let Some(mut buffer) = reovim_base::live_state::current_buffer_mut() {
        buffer.write(buf::OPTIONS_INITIALIZED, true);
        buffer.write(buf::AUTOCOMPLETE, -1);
        buffer.write(buf::AUTOREAD, -1);
        buffer.write(buf::FSYNC, -1);
        buffer.write(buf::UNDOLEVELS, NO_LOCAL_UNDOLEVEL);
        fill_buffer_texts(&mut buffer);
    }
    if let Some(mut window) = reovim_base::live_state::current_window_mut() {
        window.fill_option_texts();
    }
    reovim_check_options();
    crate::value::window::reovim_last_status(false);
    reovim_didset_options();
    crate::upcalls_l3::reovim_upcall_l3_spell_table_init();
    initial::reovim_set_init_expand_env();
    if crate::environment::access::env_exists(c"NVIM_NOTTYFAST", false) {
        set_value_or_report(indices[6], GivenValue::Boolean(false), 0);
    }
    if let Some(mut buffer) = reovim_base::live_state::current_buffer_mut() {
        crate::upcalls_l2_storage::reovim_upcall_l2s_change_save_format(&mut buffer);
    }
    if crate::environment::access::env_exists(c"MLTERM", false) {
        set_value_or_report(indices[7], GivenValue::Boolean(true), 0);
    }
    reovim_didset_options2();
    crate::environment::locale::lang_init();
    initial::set_init_fenc_default();
    // init_gettext_codeset: a `NULL` host entry (HAVE_WORKING_LIBINTL is unset).
    crate::environment::locale::with_mess_lang(initial::reovim_set_helplang_default);
}
pub fn reovim_set_init_2(_headless: bool) {
    // ILOG("startup runtimepath/packpath value: %s", p_rtp): empty without NVIM_LOG_DEBUG.
    if !lifecycle::reovim_option_was_set(super::SCROLL_INDEX) {
        reovim_set_option_default(super::SCROLL_INDEX, 2);
    }
    crate::upcalls_l6_screen::reovim_upcall_l6s_comp_col();
    let index = super::option_retired::STARTUP_INDICES[8];
    if !lifecycle::reovim_option_was_set(index) {
        reovim_base::option_values::WINDOW.set(reovim_base::live_state::screen_rows() as i64 - 1);
    }
    lifecycle::change_option_default(
        index,
        DefaultValue::Number(reovim_base::live_state::screen_rows() as i64 - 1),
    );
}
pub extern "C" fn reovim_set_init_3() {
    crate::upcalls_l5_cursor::reovim_upcall_l5c_parse_shape_opt(2);
    let redir = super::option_retired::STARTUP_INDICES[10];
    let pipe = super::option_retired::STARTUP_INDICES[9];
    let do_redir = !lifecycle::reovim_option_was_set(redir);
    let do_pipe = !lifecycle::reovim_option_was_set(pipe);
    let (csh, known) = {
        let shell = reovim_base::option_values::SHELL.read();
        let tail = crate::paths::native::invocation_tail(shell.to_bytes());
        let csh = crate::paths::native::compare_names(tail, b"csh") == 0
            || crate::paths::native::compare_names(tail, b"tcsh") == 0;
        let known = !csh
            && [
                b"sh".as_slice(),
                b"ksh",
                b"mksh",
                b"pdksh",
                b"zsh",
                b"zsh-beta",
                b"bash",
                b"fish",
                b"ash",
                b"dash",
            ]
            .iter()
            .any(|name| crate::paths::native::compare_names(tail, name) == 0);
        (csh, known)
    };
    if csh || known {
        for (index, enabled, text) in [
            (pipe, do_pipe, if csh { c"|& tee" } else { c"2>&1| tee" }),
            (redir, do_redir, if csh { c">&" } else { c">%s 2>&1" }),
        ] {
            if enabled {
                set_direct(
                    index,
                    GivenValue::Text(text),
                    0,
                    crate::options::NO_SCRIPT_ID,
                );
                lifecycle::change_option_default(
                    index,
                    DefaultValue::Text(OptionText::copy_of(text.to_bytes())),
                );
            }
        }
    }
    if reovim_base::live_state::current_buffer()
        .is_some_and(crate::storage::buffer::buffer_empty_live)
        && lifecycle::reovim_option_was_set(super::FILEFORMATS_INDEX)
    {
        reovim_set_fileformat(reovim_default_fileformat(), 2);
    }
    lifecycle::reovim_set_title_defaults();
}
