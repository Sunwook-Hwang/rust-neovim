//! Contract test verifying retired Neovim-core C trampolines no longer appear
//! in `extern "C"` blocks across `startup/`, `shada/`, `terminal/`, and `runtime/`.
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const TARGET_MODULES: &[&str] = &["startup", "shada", "terminal", "runtime"];

const RETIRED_TRAMPOLINES: &[&str] = &[
    // api
    "api_clear_error",
    "api_free_dict",
    "api_free_object",
    "api_free_string",
    "copy_string",
    "dict_set_var",
    "remote_ui_wait_for_attach",
    "vim_to_object",
    // autocmd
    "aucmd_prepbuf",
    "aucmd_restbuf",
    "has_event",
    "is_aucmd_win",
    "is_autocmd_blocked",
    // command / completion / compositor / cursor
    "cmdline_init",
    "curs_columns",
    "do_cmdline",
    "do_cmdline_cmd",
    "do_ecmd",
    "do_mousescroll",
    "filetype_maybe_enable",
    "filetype_plugin_enable",
    "mouse_find_win_inner",
    "parse_shape_opt",
    "set_no_hlsearch",
    "set_topline",
    "setmouse",
    "ui_comp_syn_init",
    "update_topline",
    "validate_cursor",
    "win_col_off",
    // diff / environment / event / ex_eval / fileio / filesystem
    "aborting",
    "appname_is_valid",
    "diff_win_options",
    "expand_env",
    "expand_env_save",
    "file_open",
    "file_open_buffer",
    "file_try_read_buffered",
    "get_appname",
    "home_replace",
    "home_replace_save",
    "init_homedir",
    "init_locale",
    "os_exepath",
    "os_fchown",
    "os_get_pid",
    "os_getenv",
    "os_getenv_noalloc",
    "os_getperm",
    "os_isdir",
    "os_mkdir_recurse",
    "os_path_exists",
    "os_realtime",
    "os_remove",
    "os_unsetenv",
    "push_additional_data",
    "readfile",
    "server_init",
    "set_lang_var",
    "signal_stop",
    "socket_address_tcp_host_end",
    "stdpaths_user_conf_subpath",
    "stdpaths_user_state_subpath",
    "time_watcher_close",
    "time_watcher_init",
    "time_watcher_start",
    "time_watcher_stop",
    "unpack_array",
    "unpack_integer",
    "unpack_keydict",
    "unpack_skip",
    "unpack_string",
    // grid / highlight / input / lua / options
    "clr_history",
    "free_string_option",
    "get_default_register_name",
    "highlight_init",
    "hist_get_array",
    "hl_add_url",
    "hl_combine_attr",
    "hl_get_term_attr",
    "init_highlight",
    "init_history",
    "input_start",
    "ins_char_typebuf",
    "line_breakcheck",
    "magic_isset",
    "map_execute_lua",
    "may_trigger_modechanged",
    "merge_modifiers",
    "name_to_color",
    "nlua_exec",
    "nlua_exec_file",
    "nlua_exec_ga",
    "nlua_init",
    "nlua_init_defaults",
    "nlua_pcall",
    "nlua_run_script",
    "op_global_reg_iter",
    "op_reg_get",
    "op_reg_set",
    "open_scriptin",
    "os_breakcheck",
    "paste_repeat",
    "schar_get_adv",
    "set_init_tablocal",
    "set_option_value",
    "state_enter",
    "state_handle_k_event",
    "ungetchars",
    "vgetc",
    "vimrc_found",
    "copy_option_part",
    // profile / regex / runtime / screen / shada / storage / syntax / text / ui
    "appended_lines_buf",
    "bt_quickfix",
    "bt_terminal",
    "buf_is_empty",
    "changed_lines",
    "default_grid_alloc",
    "deleted_lines_buf",
    "do_autocmd_uienter_all",
    "do_buffer",
    "do_source",
    "estack_init",
    "estack_pop",
    "estack_push",
    "getsourceline",
    "load_plugins",
    "ml_append_buf",
    "ml_delete_buf",
    "ml_replace_buf",
    "prof_child_enter",
    "prof_child_exit",
    "profile_init",
    "redraw_buf_line_later",
    "redraw_later",
    "redraw_statuslines",
    "regtilde",
    "runtime_init",
    "screenclear",
    "script_line_end",
    "script_line_start",
    "setcursor",
    "shada_read_everything",
    "show_cursor_info_later",
    "showmode",
    "status_redraw_buf",
    "syn_maybe_enable",
    "time_push",
    "ui_busy_start",
    "ui_busy_stop",
    "ui_cursor_shape",
    "ui_flush",
    "ui_mode_info_set",
    "unshowmode",
    "update_screen",
    "vim_beep",
    "xstrlcpy",
    // value / evaluator / marks / mbyte / normal_mode / operators / window
    "buflist_findnr",
    "buflist_new",
    "buflist_setfpos",
    "check_scrollbind",
    "cleanup_jumplist",
    "clear_oparg",
    "convert_setup",
    "decode_string",
    "do_autochdir",
    "do_modelines",
    "eval_call_provider",
    "eval_has_provider",
    "free_fmark",
    "free_xfmark",
    "func_tbl_get",
    "get_copyID",
    "get_globvar_dict",
    "get_globvar_ht",
    "get_v_event",
    "get_vim_var_list",
    "goto_tabpage",
    "handle_swap_exists",
    "make_tabpages",
    "make_windows",
    "mark_adjust_buf",
    "mark_buffer_iter",
    "mark_get",
    "mark_global_iter",
    "mark_jumplist_iter",
    "mark_set_global",
    "mark_set_local",
    "may_trigger_win_scrolled_resized",
    "mb_check_adjust_col",
    "only_one_window",
    "open_buffer",
    "restore_funccal",
    "restore_v_event",
    "save_funccal",
    "set_buflisted",
    "set_curbuf",
    "set_last_cursor",
    "set_ref_in_ht",
    "set_ref_in_list_items",
    "set_reg_var",
    "set_vim_var_list",
    "set_vim_var_nr",
    "set_vim_var_string",
    "setfname",
    "setpcmark",
    "string_convert",
    "tv_clear",
    "tv_copy",
    "tv_dict_add_nr",
    "tv_dict_find",
    "tv_dict_set_keys_readonly",
    "tv_list_alloc",
    "tv_list_append_allocated_string",
    "tv_list_append_list",
    "tv_list_append_string",
    "unpack_typval",
    "var_flavour",
    "var_set_global",
    "win_alloc_first",
    "win_close",
    "win_count",
    "win_enter",
    "win_equal",
    "win_init_size",
    "win_new_screensize",
    "win_valid",
];

fn collect_rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_rs_files(&p, out);
            } else if p.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(p);
            }
        }
    }
}

fn extract_extern_fn_names(source: &str) -> Vec<String> {
    let mut names = Vec::new();
    let bytes = source.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if let Some(pos) = source[i..].find("extern \"C") {
            let start = i + pos;
            if let Some(open_rel) = source[start..].find('{') {
                let block_start = start + open_rel + 1;
                if let Some(close_rel) = source[block_start..].find('}') {
                    let body = &source[block_start..block_start + close_rel];
                    for line in body.lines() {
                        let trimmed = line.trim();
                        if let Some(rest) = trimmed
                            .strip_prefix("fn ")
                            .or_else(|| trimmed.strip_prefix("pub fn "))
                            .or_else(|| trimmed.strip_prefix("pub(crate) fn "))
                            .or_else(|| trimmed.strip_prefix("pub(super) fn "))
                            && let Some(end) = rest.find('(')
                        {
                            let name = rest[..end].trim();
                            if !name.is_empty() {
                                names.push(name.to_string());
                            }
                        }
                    }
                    i = block_start + close_rel + 1;
                    continue;
                }
            }
            break;
        } else {
            break;
        }
    }
    names
}

#[test]
fn retired_trampolines_removed_from_startup_shada_terminal_runtime() {
    let src_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let retired: BTreeSet<&str> = RETIRED_TRAMPOLINES.iter().copied().collect();
    assert_eq!(
        retired.len(),
        RETIRED_TRAMPOLINES.len(),
        "duplicate symbol in RETIRED_TRAMPOLINES"
    );

    let mut violations = Vec::new();
    for module in TARGET_MODULES {
        let mut files = Vec::new();
        let top_file = src_root.join(format!("{module}.rs"));
        if top_file.exists() {
            files.push(top_file);
        }
        let sub_dir = src_root.join(module);
        if sub_dir.is_dir() {
            collect_rs_files(&sub_dir, &mut files);
        }
        files.sort();
        for file in files {
            let content = fs::read_to_string(&file).expect("read module source");
            let rel = file.strip_prefix(&src_root).unwrap().display().to_string();
            for sym in extract_extern_fn_names(&content) {
                if retired.contains(sym.as_str()) {
                    violations.push(format!("{rel}: extern fn {sym}"));
                }
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Found {} retired C trampoline declarations still present:\n{}",
        violations.len(),
        violations.join("\n")
    );
}
