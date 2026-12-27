//! File search contexts and the stacks and visited sets shared with Neovim.
use crate::options::ids::K_OPT_INCLUDEEXPR;
use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_e_eval_to_string_safe as eval_to_string_safe,
    reovim_upcall_l4e_v_set_text as set_vim_var_text,
};
use crate::value::window::host::{curbuf_live, curwin_live};
use core::ffi::{CStr, c_long};
use cursor::Lookup;
use reovim_base::options_consts::OptionContext;
use reovim_base::typed_refs::{BufferTag, FieldOffset, buf, win};
use std::ffi::CString;

mod cd;
pub use cd::{reovim_file_search_cd, reovim_file_search_cd_event};
pub use reovim_storage::paths::file_search::{
    Context, cursor,
    find::{OptionParts, PathSearch, Wanted},
    init::Start,
    state::split_stopdir_in_place,
};

const MAXPATHL: usize = 4096;
const VV_FNAME: i32 = 12;
const EVENT_DIRCHANGED: i32 = 44;
const EVENT_DIRCHANGEDPRE: i32 = 45;
const OPT_LOCAL: i32 = 0x02;
/// Where 'includeexpr' of a buffer was set: entry 46 of the buffer's script contexts.
const INCLUDEEXPR_CONTEXT: FieldOffset<BufferTag, OptionContext> =
    FieldOffset::new(buf::SCRIPT_CONTEXTS.offset() + 46 * size_of::<OptionContext>());

/// The rules for separators and drives of this system.
pub use crate::paths::HOST_PATH_FLAGS as PLATFORM_FLAGS;

#[cfg(windows)]
use crate::startup::globals_retired::{psepc, psepcN};

/// The full name of the current buffer. It is a copy, because expressions run during a search.
fn current_file() -> Option<CString> {
    curbuf_live()?
        .read_cstr(buf::FULL_NAME)
        .map(|name| name.to_owned())
}

/// Evaluates 'includeexpr' with `name` in |v:fname|; `None` when it is not set or fails.
fn include_expression(name: &[u8]) -> Option<CString> {
    let buffer = curbuf_live()?;
    let expression = buffer
        .read_cstr(buf::INCLUDEEXPR)
        .filter(|expression| !expression.is_empty())?
        .to_owned();
    set_vim_var_text(VV_FNAME, Some(name));
    let script =
        reovim_base::editor_globals::CURRENT_SCRIPT.enter(buffer.read(INCLUDEEXPR_CONTEXT));
    let insecure = crate::options::option_retired::c_was_set_insecurely(
        curwin_live(),
        K_OPT_INCLUDEEXPR,
        OPT_LOCAL,
    );
    let result = eval_to_string_safe(&expression, insecure, true);
    set_vim_var_text(VV_FNAME, None);
    drop(script);
    result
}

fn lookup(options: i32, count: c_long, related: Option<&CStr>) -> Lookup<'_> {
    Lookup {
        flags: options,
        count,
        related,
        platform: PLATFORM_FLAGS,
        include: include_expression,
    }
}

pub(super) fn fs_apply_cd(event: i32, pattern: &CStr, directory: &CStr) {
    crate::autocmd::fire(
        crate::autocmd::AutoEvent::current(event)
            .named(Some(pattern))
            .file(Some(directory)),
    );
}

pub(super) fn find_directory_in_path(name: &CStr, options: i32) -> Option<CString> {
    PathSearch::directory(
        name.to_bytes(),
        options,
        current_file().as_deref(),
        PLATFORM_FLAGS,
    )
}

/// The file under the cursor, or the one that is selected in Visual mode, and the line number that
/// follows it.
pub fn grab_file_name(count: i32) -> (Option<CString>, Option<i32>) {
    // FNAME_MESS, FNAME_EXP, FNAME_REL and FNAME_UNESC, and FNAME_HYP at the cursor
    let options = 1 | 2 | 16 | 32;
    if !reovim_base::editor_globals::visual_active() {
        return file_name_at_cursor(options | 4, count);
    }
    let Some((text, size)) = crate::upcalls_l5_input::reovim_upcall_l5i_nm_get_visual_text() else {
        return (None, None);
    };
    let related = current_file();
    cursor::find_selected(
        &text,
        size,
        lookup(options, count.into(), related.as_deref()),
    )
}

/// The file whose name is under or after the cursor, and the line number that follows it.
pub fn file_name_at_cursor(options: i32, count: i32) -> (Option<CString>, Option<i32>) {
    let Some((buffer, window)) = curbuf_live().zip(curwin_live()) else {
        return (None, None);
    };
    let position = window.read(win::CURSOR);
    // An include expression can change the buffer, so the line is a copy.
    let line = reovim_storage::memline::with_buf_line(buffer, position.line, |line| {
        cursor::line_text(line)
    });
    let related = current_file();
    cursor::find_in_line(
        &line,
        position.col as usize,
        lookup(options, count.into(), related.as_deref()),
    )
}

/// The file that is named in `line`.
pub(crate) fn file_name_in_line(
    line: &CStr,
    options: i32,
    related: Option<&CStr>,
) -> Option<CString> {
    cursor::find_in_line(line, 0, lookup(options, 1, related)).0
}

/// The file that is named `text`.
pub(crate) fn find_file_name_in_path(
    text: &[u8],
    options: i32,
    related: Option<&CStr>,
) -> Option<CString> {
    cursor::find_name(text, lookup(options, 1, related))
}

/// Changes to the directory of `file`; 1 when that worked. `cause` -1 is for no event.
pub fn vim_chdirfile(file: &CStr, cause: i32) -> i32 {
    cd::reovim_file_search_cd_file(file, cause, PLATFORM_FLAGS)
}

/// `e_cant_find_file_str_in_path`: `%s` is the file name.
pub const E_CANT_FIND_FILE: &core::ffi::CStr = c"E345: Can't find file \"%s\" in path";
/// `e_no_more_file_str_found_in_path`: `%s` is the file name.
pub const E_NO_MORE_FILE: &core::ffi::CStr = c"E347: No more file \"%s\" found in path";
