//! Link-time upcall targets exported for L3 `reovim-text` (`R1b`).

use core::ffi::{CStr, c_void};
use reovim_text::upcalls::{LineConversion, VisualWord};
use std::ffi::CString;

/// # Safety
/// Forwards `utfc_ptr2len` for `reovim-text::spell_wordtree`.
#[unsafe(export_name = "reovim_upcall_l3_utfc_ptr2len")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_utfc_ptr2len(p: *const u8) -> i32 {
    // SAFETY: caller guarantees `p` is a valid NUL-terminated UTF-8 byte sequence.
    unsafe { crate::os_shell::utfc_ptr2len(p) }
}

/// Forwards `reovim_spell_wordtree_compressing` for `reovim-text::spell_wordtree`.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordtree_compressing")]
pub extern "C-unwind" fn reovim_upcall_l3_spell_wordtree_compressing() {
    crate::spell::retired::reovim_spell_wordtree_compressing();
}

/// # Safety
/// Forwards `reovim_spell_sugtable_append` for `reovim-text::spell_sugtable`.
#[unsafe(export_name = "reovim_upcall_l3_spell_sugtable_append")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_sugtable_append(
    buf: *mut c_void,
    lnum: i32,
    line: *mut u8,
    len: usize,
) -> bool {
    // SAFETY: caller guarantees valid buffer pointer and line slice contract.
    unsafe { crate::spell::retired::reovim_spell_sugtable_append(buf, lnum, line, len) }
}

#[unsafe(export_name = "reovim_upcall_l3_mb_isupper")]
pub extern "C-unwind" fn reovim_upcall_l3_mb_isupper(c: i32) -> bool {
    // SAFETY: `reovim_mbyte_host` is a static live host table.
    crate::value::mbyte::reovim_mb_isupper(c)
}

#[unsafe(export_name = "reovim_upcall_l3_mb_islower")]
pub extern "C-unwind" fn reovim_upcall_l3_mb_islower(c: i32) -> bool {
    // SAFETY: `reovim_mbyte_host` is a static live host table.
    crate::value::mbyte::reovim_mb_islower(c)
}

#[unsafe(export_name = "reovim_upcall_l3_mb_toupper")]
pub extern "C-unwind" fn reovim_upcall_l3_mb_toupper(c: i32) -> i32 {
    // SAFETY: `reovim_mbyte_host` is a static live host table.
    crate::value::mbyte::reovim_mb_toupper(c)
}

/// # Safety
/// Forwards `reovim_utf_head_off` for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_utf_head_off")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_utf_head_off(
    base: *const u8,
    p: *const u8,
) -> i32 {
    // SAFETY: caller guarantees `base <= p` within a live UTF-8 buffer.
    unsafe { crate::value::mbyte::reovim_utf_head_off(base, p) }
}

/// Removes the file `path`; 0 or a negative libuv code.
#[unsafe(export_name = "reovim_upcall_l3_os_remove")]
pub fn reovim_upcall_l3_os_remove(path: &core::ffi::CStr) -> i32 {
    crate::runtime_rs::uv::error::UvError::status(crate::runtime_rs::uv::fs::unlink(path))
}

#[unsafe(export_name = "reovim_upcall_l3_log_open_memline_err")]
pub extern "C-unwind" fn reovim_upcall_l3_log_open_memline_err(line: u32) {
    crate::logging::log_line(
        4,
        c"open_buffer",
        line,
        true,
        format_args!("Error opening a new memline"),
    );
}

/// # Safety
/// `name` is a C string. The caller of `reovim-storage` frees the canonical name.
#[unsafe(export_name = "reovim_upcall_l3_enc_canonize")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_enc_canonize(name: *const u8) -> *mut u8 {
    // SAFETY: the caller gives a C string.
    unsafe { crate::value::mbyte::reovim_enc_canonize(name.cast_mut()) }
}

/// The canonical name of the encoding `name`.
#[unsafe(export_name = "reovim_upcall_l3_canonical_encoding")]
pub fn reovim_upcall_l3_canonical_encoding(name: &CStr) -> Vec<u8> {
    crate::value::mbyte::canonical_encoding(name)
}

/// How to turn text in encoding `from` into 'encoding': `Ok(None)` when it is the same, an error when no
/// conversion is known.
#[unsafe(export_name = "reovim_upcall_l3_line_conversion")]
pub fn reovim_upcall_l3_line_conversion(
    from: &CStr,
) -> Result<Option<LineConversion>, reovim_base::encoding::NoConversion> {
    let to = reovim_base::option_values::ENCODING.read();
    crate::value::mbyte::text_conversion(from, &to)
}

/// Shows `text` as a message.
#[unsafe(export_name = "reovim_upcall_l3_smsg")]
pub fn reovim_upcall_l3_smsg(text: &[u8]) {
    crate::message::smsg_bytes(0, text);
}

/// Shows how far `:mkspell` is.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordfile_progress")]
pub fn reovim_upcall_l3_spell_wordfile_progress(lnum: i32, count: i32, word: &CStr) {
    crate::spell::retired::reovim_spell_wordfile_progress(lnum, count, word);
}

/// Forwards `verbose_enter` for `reovim-text::spell_sugfile`.
#[unsafe(export_name = "reovim_upcall_l3_verbose_enter")]
pub extern "C-unwind" fn reovim_upcall_l3_verbose_enter() {
    crate::spell::retired::verbose_enter()
}

/// Forwards `verbose_leave` for `reovim-text::spell_sugfile`.
#[unsafe(export_name = "reovim_upcall_l3_verbose_leave")]
pub extern "C-unwind" fn reovim_upcall_l3_verbose_leave() {
    crate::spell::retired::verbose_leave()
}

/// Whether `path` names something, links followed.
#[unsafe(export_name = "reovim_upcall_l3_os_path_exists")]
pub fn reovim_upcall_l3_os_path_exists(path: &core::ffi::CStr) -> bool {
    crate::filesystem::os_path_exists(path)
}

/// Whether `path` is a directory, links followed.
#[unsafe(export_name = "reovim_upcall_l3_os_isdir")]
pub fn reovim_upcall_l3_os_isdir(path: &core::ffi::CStr) -> bool {
    crate::filesystem::os_isdir(path)
}

/// Shows `text` at once.
#[unsafe(export_name = "reovim_upcall_l3_spell_sugfile_show")]
pub fn reovim_upcall_l3_spell_sugfile_show(text: &CStr) {
    crate::message::msg_cstr(text, 0);
    crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
}

/// Hands each word that `expr` of 'spellsuggest' gives for `badword` to `visit`, with its score.
#[unsafe(export_name = "reovim_upcall_l3_spell_sugdrive_expr_each")]
pub fn reovim_upcall_l3_spell_sugdrive_expr_each(
    badword: &CStr,
    expr: &CStr,
    visit: &mut dyn FnMut(&[u8], i32),
) {
    crate::spell::retired::reovim_spell_sugdrive_expr_each(badword, expr, visit);
}

/// The directory of the user for data.
#[unsafe(export_name = "reovim_upcall_l3_data_home")]
pub fn reovim_upcall_l3_data_home() -> Option<Vec<u8>> {
    crate::environment::stdpaths::get_xdg_home_bytes(1)
}

/// Makes `path` and what is missing above it for `reovim-text::spell_wordlist`; true when it is there.
#[unsafe(export_name = "reovim_upcall_l3_os_mkdir_recurse")]
pub fn reovim_upcall_l3_os_mkdir_recurse(path: &core::ffi::CStr, mode: i32) -> bool {
    crate::filesystem::operations::mkdir_recurse(path, mode).is_ok()
}

/// A name for a temporary file.
#[unsafe(export_name = "reovim_upcall_l3_tempname")]
pub fn reovim_upcall_l3_tempname() -> Option<std::ffi::CString> {
    crate::filesystem::tempdir::next_name()
}

/// Whether the directory of the file `path` exists.
#[unsafe(export_name = "reovim_upcall_l3_directory_exists")]
pub fn reovim_upcall_l3_directory_exists(path: &core::ffi::CStr) -> bool {
    crate::paths::native::directory_exists(path)
}

/// `name` with the home directory as `~`.
#[unsafe(export_name = "reovim_upcall_l3_home_replaced")]
pub fn reovim_upcall_l3_home_replaced(name: &CStr) -> Vec<u8> {
    let mut short = vec![0; 4096];
    let len = crate::environment::home::home_replace_into(name.to_bytes(), &mut short, true);
    short.truncate(len);
    short
}

/// The number of the loaded buffer of the file `name`, and whether it is changed.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordlist_buffer")]
pub fn reovim_upcall_l3_spell_wordlist_buffer(name: &CStr) -> Option<(i32, bool)> {
    crate::storage::buffer_retired::buflist_findname_exp(Some(name))
        .filter(|buffer| buffer.is_loaded())
        .map(|buffer| {
            let changed = crate::storage::undo::undo_buffer_changed(buffer);
            (buffer.number(), changed)
        })
}

/// Reads the file of buffer number `buffer` again; nothing when the buffer is gone.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordlist_reload")]
pub fn reovim_upcall_l3_spell_wordlist_reload(buffer: i32) {
    crate::spell::retired::reovim_spell_wordlist_reload(buffer);
}

/// Sets the local 'spellfile'.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordlist_set")]
pub fn reovim_upcall_l3_spell_wordlist_set(name: &CStr) {
    crate::spell::retired::reovim_spell_wordlist_set(name);
}

/// # Safety
/// Forwards `environment::reovim_expand_env` for `reovim-text::spell_language`.
#[unsafe(export_name = "reovim_upcall_l3_expand_env")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_expand_env(
    src: *const u8,
    dst: *mut u8,
    dstlen: i32,
) {
    // SAFETY: caller guarantees NUL-terminated `src` and writable `dst` of `dstlen` bytes.
    unsafe {
        crate::environment::reovim_expand_env(src, dst, dstlen);
    }
}

/// # Safety
/// Compares two paths by `os_fileinfo` on non-Unix platforms for `reovim-text::spell_language`.
#[cfg(not(unix))]
#[unsafe(export_name = "reovim_upcall_l3_same_file_nonunix")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_same_file_nonunix(
    a: *const u8,
    b: *const u8,
) -> bool {
    // SAFETY: caller guarantees NUL-terminated paths `a` and `b`.
    unsafe {
        let (Some(sa), Some(sb)) = (
            crate::filesystem::fileinfo(core::ffi::CStr::from_ptr(a.cast())),
            crate::filesystem::fileinfo(core::ffi::CStr::from_ptr(b.cast())),
        ) else {
            return false;
        };
        let a_words = (&raw const sa).cast::<u64>();
        let b_words = (&raw const sb).cast::<u64>();
        *a_words == *b_words && *a_words.add(6) == *b_words.add(6)
    }
}

/// Emits the wrap-around navigation warning unless `shortmess` contains `'s'`.
#[unsafe(export_name = "reovim_upcall_l3_nav_wrap_warn")]
pub extern "C-unwind" fn reovim_upcall_l3_nav_wrap_warn(backwards: bool) {
    if !reovim_base::option_values::shortmess(b's') {
        crate::spell::retired::reovim_spell_navigation_warning(backwards);
    }
}

/// Starts the list of `z=` for the word `bad` and returns whether 'rightleft' is set.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_choose_begin")]
pub fn reovim_upcall_l3_sugcmd_choose_begin(bad: &[u8]) -> bool {
    let rl = reovim_base::live_state::current_window()
        .is_some_and(|window| window.read(reovim_base::typed_refs::win::RIGHTLEFT) != 0);
    reovim_base::editor_globals::set_cmdmsg_rl(rl);
    crate::message::reovim_msg_start();
    reovim_base::editor_globals::set_msg_row(reovim_base::live_state::screen_rows() - 1);
    reovim_base::editor_globals::set_lines_left(reovim_base::live_state::screen_rows());
    let (prefix, suffix) = if rl {
        (b":ot \"".as_slice(), b"\" egnahC".as_slice())
    } else {
        (b"Change \"".as_slice(), b"\" to:".as_slice())
    };
    crate::message::msg_puts_bytes(&[prefix, bad, suffix].concat());
    crate::message::reovim_msg_clr_eos();
    crate::message::reovim_msg_putchar(i32::from(b'\n'));
    reovim_base::editor_globals::set_msg_scroll(1);
    rl
}

/// Prints a part of a message.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_msg_puts")]
pub fn reovim_upcall_l3_sugcmd_msg_puts(text: &[u8]) {
    crate::message::msg_puts_bytes(text);
}

/// Advances message column via `reovim_msg_advance`.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_msg_advance")]
pub extern "C-unwind" fn reovim_upcall_l3_sugcmd_msg_advance(col: i32) {
    crate::message::reovim_msg_advance(col);
}

/// Prompts the user to pick a suggestion number and restores message scroll state.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_choose_prompt")]
pub extern "C-unwind" fn reovim_upcall_l3_sugcmd_choose_prompt(
    count: i32,
    msg_scroll_save: i32,
) -> i32 {
    // SAFETY: the prompt gets no callback data and a local `mouse_used`; the row count is a global.
    unsafe {
        let mut mouse_used = false;
        reovim_base::editor_globals::set_cmdmsg_rl(false);
        reovim_base::editor_globals::set_msg_col(0);
        let mut selected = crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input(
            core::ptr::null_mut(),
            0,
            false,
            &raw mut mouse_used,
        );
        if mouse_used {
            selected = count + 1
                - (reovim_base::editor_globals::cmdline_row()
                    - reovim_base::editor_globals::mouse_row());
        }
        reovim_base::editor_globals::set_lines_left(reovim_base::live_state::screen_rows());
        reovim_base::editor_globals::set_msg_scroll(msg_scroll_save);
        selected
    }
}

/// Takes the Visual area as the word for `z=`: ends Visual mode with the cursor at its start.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_visual_select")]
pub fn reovim_upcall_l3_sugcmd_visual_select() -> VisualWord {
    use reovim_base::{
        Position, editor_globals,
        live_state::{current_window, current_window_mut},
        typed_refs::win,
    };
    if !editor_globals::visual_active() {
        return VisualWord::Inactive;
    }
    let visual = editor_globals::VISUAL.get();
    let Some(mut window) = current_window_mut() else {
        return VisualWord::Inactive;
    };
    let cursor = window.read(win::CURSOR);
    if cursor.line != visual.line {
        crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(crate::message::host::shell_bell() << 1);
        return VisualWord::SeveralLines;
    }
    let col = cursor.col.min(visual.col);
    window.write(win::CURSOR, Position { col, ..cursor });
    let len = (cursor.col - visual.col).abs() + 1;
    // ModeChanged runs here: the cursor is read again.
    crate::upcalls_l5_input::reovim_upcall_l5i_nm_end_visual_mode();
    let col = current_window().map_or(0, |window| window.read(win::CURSOR).col);
    VisualWord::Selected(
        len.min(crate::upcalls_l5_input::reovim_upcall_l5i_nm_cursor_line_len() - col),
    )
}

/// A copy of the cursor line.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_cursor_line")]
pub fn reovim_upcall_l3_sugcmd_cursor_line() -> CString {
    let line = reovim_base::live_state::current_window().map_or(0, |window| {
        window.read(reovim_base::typed_refs::win::CURSOR).line
    });
    reovim_base::live_state::current_buffer_mut()
        .and_then(|mut buffer| {
            let text = crate::storage::memline::ml_get_line_bytes(&mut buffer, line);
            CString::new(crate::storage::memline::line_text(text)).ok()
        })
        .unwrap_or_default()
}

/// Saves undo state at cursor and returns whether `u_save_cursor` succeeded (`OK == 1`).
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_undo_save_cursor")]
pub extern "C-unwind" fn reovim_upcall_l3_sugcmd_undo_save_cursor() -> bool {
    crate::storage::undo::reovim_undo_save_cursor() == 1
}

/// Puts the change into the redo buffer and makes `new_line` the text of line `lnum`.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_apply_replace")]
pub fn reovim_upcall_l3_sugcmd_apply_replace(
    lnum: i32,
    new_line: &CStr,
    col: i32,
    redo_len: i32,
    orglen: i32,
    wordlen: i32,
) {
    crate::upcalls_l5_input::reovim_upcall_l5i_buf_reset_redobuff();
    let changed = new_line.to_bytes().get(col as usize..).unwrap_or_default();
    let length = usize::try_from(redo_len).map_or(changed.len(), |len| len.min(changed.len()));
    reovim_base::key_input::change_redo(|redo| {
        redo.append(b"ciw");
        redo.append_literally(&changed[..length], length == changed.len());
    });
    crate::upcalls_l5_input::reovim_upcall_l5i_buf_append_char_redobuff(27);
    crate::storage::memline::replace_current_line(lnum, new_line.to_bytes());
    crate::storage::change::inserted_bytes(lnum, col, orglen, wordlen);
}

#[unsafe(export_name = "reovim_upcall_l3_regex_mb_tolower")]
pub extern "C-unwind" fn reovim_upcall_l3_regex_mb_tolower(c: i32) -> i32 {
    // SAFETY: pure codepoint lowercase conversion.
    crate::value::mbyte::reovim_mb_tolower(c)
}

/// # Safety
/// Resolves mark `name` in `(buf, win)` into `(line_out, col_out)`.
#[unsafe(export_name = "reovim_upcall_l3_regex_mark_position")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_mark_position(
    buf: *mut c_void,
    win: *mut c_void,
    name: i32,
    line_out: *mut i32,
    col_out: *mut i32,
) -> bool {
    // SAFETY: caller guarantees writable `line_out`/`col_out` and live `buf`/`win`.
    unsafe {
        let mark = crate::upcalls_l5_edit::reovim_upcall_l5e_m_get(
            reovim_base::typed_refs::BufferRef::from_raw_unchecked(buf),
            reovim_base::typed_refs::WindowRef::from_raw(win),
            0,
            name,
        );
        let Some(mark) = mark else {
            return false;
        };
        *line_out = mark.position.line;
        *col_out = mark.position.col;
        true
    }
}

/// Allocates a list with one reference for `reovim-text::regex_engine`.
#[unsafe(export_name = "reovim_upcall_l3_regex_tv_list_alloc")]
pub extern "C-unwind" fn reovim_upcall_l3_regex_tv_list_alloc(len: i64) -> *mut c_void {
    crate::value::owned::OwnedList::with_capacity(len as isize)
        .into_raw()
        .cast()
}

/// # Safety
/// Appends `len` bytes at `s`, or all of the text there for -1, for `reovim-text::regex_engine`.
#[unsafe(export_name = "reovim_upcall_l3_regex_tv_list_append_string")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_tv_list_append_string(
    list: *mut c_void,
    s: *const u8,
    len: isize,
) {
    // SAFETY: caller guarantees `list` came from the function above and `s` is null or valid.
    unsafe {
        let list = &mut *list.cast::<crate::value::List>();
        if s.is_null() || len < 0 {
            list.append_text((!s.is_null()).then(|| core::ffi::CStr::from_ptr(s.cast())));
        } else {
            list.append_bytes(core::slice::from_raw_parts(s, len as usize));
        }
    }
}

/// # Safety
/// Computes virtual column width of the first `col` bytes of `text`, line `line` of `win`.
#[unsafe(export_name = "reovim_upcall_l3_regex_virtual_width")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_virtual_width(
    win: *mut c_void,
    line: i32,
    text: *const u8,
    col: i32,
) -> i32 {
    // SAFETY: the caller gives a live window and the NUL-terminated text of its line.
    unsafe {
        let win = reovim_base::typed_refs::LiveWindow::from_raw(win).expect("live window pointer");
        crate::upcalls_l5_cursor::reovim_upcall_l5c_text_cells(win, line, text, col)
    }
}

/// Searches forward for `pattern`, for `:spellrepall`.
#[unsafe(export_name = "reovim_upcall_l3_out_do_search")]
pub fn reovim_upcall_l3_out_do_search(pattern: &CStr) -> bool {
    let len = pattern.count_bytes();
    // SAFETY: the pattern is a C string of `len` bytes that is only read; the other pointers are null.
    let found = unsafe {
        crate::search::patterns::reovim_do_search(
            core::ptr::null_mut(),
            47,
            47,
            pattern.as_ptr().cast_mut().cast(),
            len,
            1,
            0x400,
            core::ptr::null_mut(),
        )
    };
    found != 0
}

/// Makes `text` line `lnum` of the current buffer.
#[unsafe(export_name = "reovim_upcall_l3_out_replace_line")]
pub fn reovim_upcall_l3_out_replace_line(lnum: i32, text: &[u8]) -> bool {
    crate::storage::memline::replace_current_line(lnum, text)
}

/// Emits a single character via `msg_putchar` for `reovim-text::spell_output`.
#[unsafe(export_name = "reovim_upcall_l3_out_msg_putchar")]
pub extern "C-unwind" fn reovim_upcall_l3_out_msg_putchar(c: i32) {
    crate::message::reovim_msg_putchar(c);
}

/// Opens a new window with copied `'spelllang'` and `'spell'` enabled for `:spelldump`,
/// returning `true` when the new buffer is empty and ready for dumping.
#[unsafe(export_name = "reovim_upcall_l3_out_ex_dump_open_new_buf")]
pub extern "C-unwind" fn reovim_upcall_l3_out_ex_dump_open_new_buf() -> bool {
    const OPT_SPELL: i32 = crate::options::ids::K_OPT_SPELL;
    const OPT_SPELLLANG: i32 = crate::options::ids::K_OPT_SPELLLANG;
    // SAFETY: Mirrors the original `spell::output::ex_dump` option and buffer setup.
    unsafe {
        let language = crate::options::reovim_get_option_value(OPT_SPELLLANG, 2);
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(c"new");
        crate::options::reovim_set_option_value_give_err(
            OPT_SPELL,
            crate::options::OptionValue {
                kind: 0,
                data: crate::options::OptionData { boolean: 1 },
            },
            2,
        );
        crate::options::reovim_set_option_value_give_err(OPT_SPELLLANG, language, 2);
        crate::options::reovim_optval_free(language);
        let buf = reovim_base::live_state::current_buffer_ptr();
        crate::storage::buffer::reovim_buffer_empty(buf)
    }
}

#[unsafe(no_mangle)]
pub fn reovim_upcall_l3_spell_source_begin(name: &core::ffi::CStr) {
    use crate::value::execution_stack::{Kind, Name, push};
    push(Kind::Spell, Some(Name::Shared(name.into())), 0);
}

#[unsafe(no_mangle)]
pub fn reovim_upcall_l3_spell_source_end() {
    crate::value::execution_stack::pop();
}
