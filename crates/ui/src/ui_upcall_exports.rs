//! L6 (`ui` and `ui_client`) link-time downcall shims for L1–L5 (`upcalls_l6_ui.rs`).
use crate::message::{ExtChunk, HistoryEntry, ShownMessage};
use crate::script::api_build::with_scratch_arena;
use crate::script::api_object::{
    ApiArray, ApiData, ApiObject, ApiString, HlAttrs, empty_string, lent,
};
use crate::ui as u;
use crate::ui::retired as ur;
use crate::value::abi_types::ScreenGrid;
use core::ffi::c_void;
use reovim_base::screen_grid::LineSpan;
type S = ApiString;
type A = ApiArray;
type O = ApiObject;
type B = bool;
type I = i64;
type N = i32;
macro_rules! e {
    // Any caller may call it with any values: the types are plain scalars, and `$body` is safe code.
    (safe $name:ident, ($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        pub extern "C-unwind" fn $name($($arg: $ty),*) $(-> $ret)? {
            $body
        }
        const _: () = {
            $(reovim_command::assert_scalar::<$ty>();)*
            $(reovim_command::assert_scalar::<$ret>();)?
        };
    };
}
e!(safe reovim_upcall_l6u_init, (), u::init());
e!(
    safe reovim_upcall_l6u_do_autocmd_uienter_all,
    (),
    u::do_autocmd_uienter_all()
);
e!(safe reovim_upcall_l6u_flush, (), u::flush());
e!(safe reovim_upcall_l6u_has, (ext: N) -> B, ur::ui_has(ext));
e!(safe reovim_upcall_l6u_count, () -> usize, ur::ui_count());
e!(safe reovim_upcall_l6u_cursor_shape, (), u::ui_cursor_shape());
e!(
    safe reovim_upcall_l6u_cursor_shape_no_check_conceal,
    (),
    u::reovim_ui_cursor_shape_no_check_conceal()
);
e!(safe reovim_upcall_l6u_cursor_goto, (row: N, col: N), ur::ui_cursor_goto(row, col));
e!(safe reovim_upcall_l6u_grid_cursor_goto, (grid: N, row: N, col: N), u::reovim_ui_grid_cursor_goto(grid, row, col));
e!(safe reovim_upcall_l6u_check_cursor_grid, (grid: N), u::reovim_ui_check_cursor_grid(grid));
e!(safe reovim_upcall_l6u_current_row, () -> N, ur::ui_current_row());
e!(safe reovim_upcall_l6u_current_col, () -> N, ur::ui_current_col());
e!(safe reovim_upcall_l6u_busy_start, (), u::ui_busy_start());
e!(safe reovim_upcall_l6u_busy_stop, (), u::ui_busy_stop());
e!(
    safe reovim_upcall_l6u_mode_info_set,
    (),
    u::reovim_ui_mode_info_set()
);
e!(
    safe reovim_upcall_l6u_check_mouse,
    (),
    u::reovim_ui_check_mouse()
);
e!(safe reovim_upcall_l6u_mouse_has, (mode: N) -> B, u::reovim_ui_mouse_has(mode));
e!(
    safe reovim_upcall_l6u_default_colors_set,
    (),
    u::reovim_ui_default_colors_set()
);
e!(safe reovim_upcall_l6u_refresh, (), u::reovim_ui_refresh());
e!(safe reovim_upcall_l6u_rgb_attached, () -> B, ur::ui_rgb_attached());
e!(safe reovim_upcall_l6u_gui_attached, () -> B, ur::ui_gui_attached());
e!(safe reovim_upcall_l6u_active, () -> usize, ur::ui_active());
e!(safe reovim_upcall_l6u_vim_beep, (val: u32), ur::vim_beep(val));
#[unsafe(export_name = "reovim_upcall_l6u_line")]
pub fn reovim_upcall_l6u_line(
    grid: &ScreenGrid,
    row: N,
    invalid_row: B,
    span: LineSpan,
    attribute: N,
    wrap: B,
) {
    u::reovim_ui_line(grid, row, invalid_row, span, attribute, wrap);
}
#[unsafe(export_name = "reovim_upcall_l6u_c_chdir")]
pub fn reovim_upcall_l6u_c_chdir(path: &core::ffi::CStr) {
    ur::ui_call_chdir(S {
        data: path.as_ptr().cast_mut().cast(),
        size: path.count_bytes(),
    });
}
fn build_cmdline_block_line(arena: &mut crate::allocation::Arena, text: &[u8]) -> ApiArray {
    use crate::script::api_build::{Slots, arena_bytes};
    let mut item = Slots::objects(Some(arena), 3);
    item.push(ApiObject {
        kind: 2,
        data: ApiData { integer: 0 },
    });
    item.push(arena_bytes(Some(arena), text).into());
    item.push(ApiObject {
        kind: 2,
        data: ApiData { integer: 0 },
    });
    let mut content = Slots::objects(Some(arena), 1);
    content.push(ApiObject {
        kind: 5,
        data: ApiData {
            array: item.into_array(),
        },
    });
    content.into_array()
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_c_cmdline_block_append(line: &[u8]) {
    with_scratch_arena(|arena| {
        let content = build_cmdline_block_line(arena, line);
        ur::ui_call_cmdline_block_append(content);
    });
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_c_cmdline_block_show(lines: &[Vec<u8>]) {
    use crate::script::api_build::Slots;
    with_scratch_arena(|arena| {
        let mut block = Slots::objects(Some(arena), lines.len());
        for line in lines {
            let content = build_cmdline_block_line(arena, line);
            block.push(ApiObject {
                kind: 5,
                data: ApiData { array: content },
            });
        }
        ur::ui_call_cmdline_block_show(block.into_array());
    });
}
e!(safe reovim_upcall_l6u_c_cmdline_pos, (pos: I, lv: I), ur::ui_call_cmdline_pos(pos, lv));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_c_cmdline_show(
    chunks: &[reovim_state::upcalls_l6_ui::CmdlineChunk<'_>],
    pos: I,
    firstc: &[u8],
    prompt: &[u8],
    indent: I,
    level: I,
    hl_id: I,
) {
    use crate::script::api_build::{Slots, arena_array_of, arena_bytes};
    with_scratch_arena(|arena| {
        let mut content = Slots::objects(Some(arena), chunks.len());
        let number = |n: i32| ApiObject {
            kind: 2,
            data: ApiData { integer: n.into() },
        };
        for chunk in chunks {
            let item = [
                number(chunk.attr),
                arena_bytes(Some(arena), chunk.text).into(),
                number(chunk.hl),
            ];
            content.push(arena_array_of(Some(arena), &item).into());
        }
        ur::ui_call_cmdline_show(
            content.into_array(),
            pos,
            lent(firstc),
            lent(prompt),
            indent,
            level,
            hl_id,
        );
    });
}
e!(safe reovim_upcall_l6u_c_error_exit, (st: I), ur::ui_call_error_exit(st));
e!(safe reovim_upcall_l6u_c_grid_destroy, (g: I), ur::ui_call_grid_destroy(g));
e!(safe reovim_upcall_l6u_c_grid_resize, (g: I, w: I, h: I), ur::ui_call_grid_resize(g, w, h));
e!(safe reovim_upcall_l6u_c_grid_scroll, (g: I, t: I, b: I, l: I, r: I, rows: I, cols: I), ur::ui_call_grid_scroll(g, t, b, l, r, rows, cols));
#[unsafe(export_name = "reovim_upcall_l6u_c_hl_attr_define")]
pub fn reovim_upcall_l6u_c_hl_attr_define(id: N, attrs: HlAttrs) {
    ur::ui_call_hl_attr_define(id, attrs);
}
/// Builds the `msg_showcmd` UI array payload into caller-owned stack slots.
fn build_showcmd_content(
    command: &core::ffi::CStr,
    chunk: &mut [ApiObject; 3],
    content: &mut [ApiObject; 1],
) -> ApiArray {
    let zero = ApiObject {
        kind: 2,
        data: ApiData { integer: 0 },
    };
    *chunk = [zero; 3];
    *content = [zero; 1];
    let bytes = command.to_bytes();
    let size = if bytes.is_empty() {
        0
    } else {
        chunk[1] = ApiObject {
            kind: 4,
            data: ApiData {
                string: lent(bytes),
            },
        };
        content[0] = ApiObject {
            kind: 5,
            data: ApiData {
                array: ApiArray {
                    size: chunk.len(),
                    capacity: chunk.len(),
                    items: chunk.as_mut_ptr(),
                },
            },
        };
        1
    };
    ApiArray {
        size,
        capacity: content.len(),
        items: content.as_mut_ptr(),
    }
}

#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_c_msg_showcmd(command: &core::ffi::CStr) {
    let zero = ApiObject {
        kind: 2,
        data: ApiData { integer: 0 },
    };
    let mut chunk = [zero; 3];
    let mut content = [zero; 1];
    let array = build_showcmd_content(command, &mut chunk, &mut content);
    ur::ui_call_msg_showcmd(array);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_c_option_set(
    name: &core::ffi::CStr,
    value: reovim_base::options_consts::HeldValue,
) {
    let name = name.to_bytes();
    let name = ApiString {
        data: name.as_ptr().cast_mut(),
        size: name.len(),
    };
    let value = reovim_state::script::api_own::OwnedObject::from(value);
    ur::ui_call_option_set(name, *value.get());
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_c_restart(address: &core::ffi::CStr) {
    let bytes = address.to_bytes();
    ur::ui_call_restart(ApiString {
        data: bytes.as_ptr().cast_mut(),
        size: bytes.len(),
    });
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_c_set_title(title: Option<&core::ffi::CStr>) {
    ur::ui_call_set_title(title);
}
e!(safe reovim_upcall_l6u_c_stop, (), ur::ui_call_stop());
e!(safe reovim_upcall_l6u_c_suspend, (), ur::ui_call_suspend());
e!(safe reovim_upcall_l6u_c_win_close, (g: I), ur::ui_call_win_close(g));
e!(safe reovim_upcall_l6u_c_win_hide, (g: I), ur::ui_call_win_hide(g));
e!(
    safe reovim_upcall_l6u_c_cmdline_block_hide,
    (),
    ur::ui_call_cmdline_block_hide()
);
e!(safe reovim_upcall_l6u_c_cmdline_hide, (lv: I, ab: B), ur::ui_call_cmdline_hide(lv, ab));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_c_cmdline_special_char(c: &[u8], shift: B, level: I) {
    ur::ui_call_cmdline_special_char(lent(c), shift, level);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_c_set_icon(icon: Option<&core::ffi::CStr>) {
    ur::ui_call_set_icon(icon);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_msg_history_show(entries: &[HistoryEntry], previous_command: B) {
    with_scratch_arena(|arena| {
        ur::ui_call_msg_history_show(HistoryEntry::api_array(entries, arena), previous_command);
    });
}
e!(safe reovim_upcall_l6u_c_msg_set_pos, (g: I, r: I, sc: B, sep: u32, z: I, ci: I), ur::ui_call_msg_set_pos(g, r, sc, sep, z, ci));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_msg_show(message: &ShownMessage<'_>) {
    let text = |text: Option<&core::ffi::CStr>| match text {
        Some(text) => lent(text.to_bytes()),
        None => empty_string(),
    };
    with_scratch_arena(|arena| {
        ur::ui_call_msg_show(
            text(message.kind),
            ExtChunk::api_array(message.chunks, arena),
            message.replace_last,
            message.history,
            message.append,
            message.id,
            text(message.trigger),
        );
    });
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_msg_showmode(chunks: &[ExtChunk]) {
    with_scratch_arena(|arena| ur::ui_call_msg_showmode(ExtChunk::api_array(chunks, arena)));
}
e!(safe reovim_upcall_l6u_c_win_external_pos, (g: I, w: N), ur::ui_call_win_external_pos(g, w));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_c_win_float_pos(pos: &reovim_state::upcalls_l6_ui::WinFloatPos<'_>) {
    ur::ui_call_win_float_pos(ur::WinFloatPosArgs {
        grid: pos.grid,
        win: pos.win,
        anchor: lent(pos.anchor.to_bytes()),
        anchor_grid: pos.anchor_grid,
        anchor_row: pos.anchor_row,
        anchor_col: pos.anchor_col,
        mouse_enabled: pos.mouse_enabled,
        zindex: pos.zindex,
        compindex: pos.compindex,
        screen_row: pos.screen_row,
        screen_col: pos.screen_col,
    });
}
e!(safe reovim_upcall_l6u_c_win_pos, (g: I, w: N, sr: I, sc: I, wd: I, ht: I), ur::ui_call_win_pos(g, w, sr, sc, wd, ht));
e!(safe reovim_upcall_l6u_c_win_viewport, (g: I, w: N, tl: I, bl: I, cl: I, cc: I, lc: I, sd: I), ur::ui_call_win_viewport(ur::WinViewportArgs { grid: g, win: w, topline: tl, botline: bl, curline: cl, curcol: cc, line_count: lc, scroll_delta: sd }));
e!(safe reovim_upcall_l6u_c_win_viewport_margins, (g: I, w: N, t: I, b: I, l: I, r: I), ur::ui_call_win_viewport_margins(g, w, t, b, l, r));
e!(
    safe reovim_upcall_l6u_free_all_mem,
    (),
    u::reovim_ui_free_all_mem()
);

/// Link-time L3->L6 downcall for `clear_matches`.
#[unsafe(export_name = "reovim_upcall_l3_match_clear_matches")]
pub fn reovim_upcall_l3_match_clear_matches(win: &mut reovim_state::typed_refs::LiveWindowMut<'_>) {
    crate::matches::abi::reovim_match_clear_matches(win);
}

macro_rules! syn_upcall {
    (safe $name:ident, ($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?, $body:expr) => {
        /// Link-time downcall into L6 `reovim-ui::syntax`.
        #[unsafe(export_name = stringify!($name))]
        pub extern "C-unwind" fn $name($($arg: $ty),*) $(-> $ret)? {
            $body
        }
    };
    (rust $name:ident, ($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?, $body:expr) => {
        /// Link-time downcall into L6 `reovim-ui::syntax`.
        #[unsafe(export_name = stringify!($name))]
        pub fn $name($($arg: $ty),*) $(-> $ret)? {
            $body
        }
    };
}
syn_upcall!(
    safe reovim_upcall_l3_reset_expand_highlight,
    (),
    crate::syntax::reovim_reset_expand_highlight()
);
syn_upcall!(rust reovim_upcall_l3_reset_synblock, (window: &mut reovim_state::typed_refs::LiveWindowMut<'_>), crate::syntax::reset_synblock(window));
/// Sets what the argument of `:echohl` completes to.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_syn_set_context_echohl(
    xp: &reovim_base::expand::Expand,
    argument: &core::ffi::CStr,
) {
    crate::syntax::set_context_in_echohl_cmd(xp, argument);
}
/// Sets what the argument of `:syntax` completes to.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_syn_set_context_syntax(
    xp: &reovim_base::expand::Expand,
    argument: &core::ffi::CStr,
) {
    crate::syntax::set_context_in_syntax_cmd(xp, argument);
}
syn_upcall!(safe reovim_upcall_l6u_syn_get_stack_item, (a0: i32) -> i32, crate::syntax::reovim_syn_get_stack_item(a0));
syn_upcall!(safe reovim_upcall_l6u_syn_get_sub_char, () -> i32, crate::syntax::reovim_syn_get_sub_char());
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_syn_get_id(
    window: reovim_base::typed_refs::LiveWindow<'_>,
    line: i32,
    col: i32,
    trans: bool,
    keep: bool,
) -> i32 {
    crate::syntax::syn_get_id(&mut window.to_mut(), line, col, trans, None, keep)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_syn_get_info() -> (i32, i32) {
    let mut sequence = 0;
    let flags = crate::syntax::get_syntax_info(&mut sequence);
    (flags, sequence)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_syn_fold_level(
    window: reovim_base::typed_refs::LiveWindow<'_>,
    line: i32,
) -> i32 {
    crate::syntax::syn_get_foldlevel(&mut window.to_mut(), line)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_syn_match_again() {
    crate::syntax::match_again();
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_syn_forget(buffer: reovim_base::typed_refs::LiveBuffer<'_>) {
    crate::syntax::forget_buffer(buffer);
}
/// Whether text of `window` can have syntax items.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_syn_present(window: reovim_base::typed_refs::LiveWindow<'_>) -> bool {
    crate::syntax::syntax_present(window)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_syn_get_syntax_name(
    xp: &reovim_base::expand::Expand,
    idx: i32,
    take: &mut reovim_base::expand::TakeName<'_>,
) -> bool {
    crate::syntax::reovim_get_syntax_name(xp, idx, take)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_syn_get_syntime_arg(
    xp: &reovim_base::expand::Expand,
    idx: i32,
    take: &mut reovim_base::expand::TakeName<'_>,
) -> bool {
    crate::syntax::reovim_get_syntime_arg(xp, idx, take)
}
syn_upcall!(
    safe reovim_upcall_l6u_syn_maybe_enable,
    (),
    crate::syntax::reovim_syn_maybe_enable()
);

/// Whether the syntax at byte `col` of line `lnum` of `w` lets the text be spell checked.
#[unsafe(export_name = "reovim_upcall_l3_syn_can_spell")]
pub fn reovim_upcall_l3_syn_can_spell(
    w: reovim_base::typed_refs::LiveWindow<'_>,
    lnum: i32,
    col: i32,
) -> bool {
    let mut can = false;
    crate::syntax::syn_get_id(&mut w.to_mut(), lnum, col, false, Some(&mut can), false);
    can
}

/// Sets what the argument of `:sign` completes to.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_sign_set_context_in_sign_cmd(
    xp: &reovim_base::expand::Expand,
    argument: &core::ffi::CStr,
) {
    crate::signs::abi::reovim_sign_set_context_in_sign_cmd(xp, argument);
}

/// # Safety
/// Reports whether buffer `buf` currently has any signs placed.
#[unsafe(export_name = "reovim_upcall_l2_buf_has_signs")]
pub fn reovim_upcall_l2_buf_has_signs(buffer: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
    crate::signs::buf_has_signs(buffer.raw())
}

/// Returns the Vimscript list of signs placed in `buffer`.
#[unsafe(export_name = "reovim_upcall_l2_get_buffer_signs")]
pub fn reovim_upcall_l2_get_buffer_signs(
    buffer: reovim_base::typed_refs::LiveBuffer<'_>,
) -> crate::value::owned::OwnedList {
    crate::signs::get_buffer_signs(buffer.raw())
}

/// Writes the bytes of the sign text cells `text` into `buffer`, with a NUL behind them.
#[unsafe(export_name = "reovim_upcall_l6u_sign_describe_text")]
pub fn reovim_upcall_l6u_sign_describe_text(buffer: &mut [u8], text: &[u32; 2]) -> usize {
    crate::signs::describe_sign_text_into(buffer, text)
}

/// Returns the `idx`-th defined sign name for command-line completion.
#[unsafe(export_name = "reovim_upcall_l6u_sign_get_name")]
pub fn reovim_upcall_l6u_sign_get_name(
    xp: &reovim_base::expand::Expand,
    idx: i32,
    take: &mut reovim_base::expand::TakeName<'_>,
) -> bool {
    crate::signs::commands::get_sign_name(xp, idx, take)
}

/// Frees all sign definitions during shutdown.
#[unsafe(export_name = "reovim_upcall_l6u_sign_free_all")]
pub extern "C-unwind" fn reovim_upcall_l6u_sign_free_all() {
    crate::signs::free_signs();
}

#[unsafe(export_name = "reovim_upcall_l6u_menu_show_popupmenu")]
pub extern "C-unwind" fn reovim_upcall_l6u_menu_show_popupmenu(
    state: i32,
    visual_active: bool,
    visual_select: bool,
    finish_op: bool,
) {
    crate::menu::execution::reovim_show_popupmenu(state, visual_active, visual_select, finish_op);
}

/// Returns the `idx`-th menu name for command-line completion.
#[unsafe(export_name = "reovim_upcall_l6u_menu_get_name")]
pub fn reovim_upcall_l6u_menu_get_name(
    xp: &reovim_base::expand::Expand,
    idx: i32,
    take: &mut reovim_base::expand::TakeName<'_>,
) -> bool {
    crate::menu::retired::get_menu_name(xp, idx, take)
}

/// Returns the `idx`-th menu entry name for command-line completion.
#[unsafe(export_name = "reovim_upcall_l6u_menu_get_names")]
pub fn reovim_upcall_l6u_menu_get_names(
    xp: &reovim_base::expand::Expand,
    idx: i32,
    take: &mut reovim_base::expand::TakeName<'_>,
) -> bool {
    crate::menu::retired::get_menu_names(xp, idx, take)
}

/// Sets what the argument of the menu command `command` completes to.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_menu_set_context(
    xp: &reovim_base::expand::Expand,
    command: &core::ffi::CStr,
    argument: &core::ffi::CStr,
    force: bool,
) {
    crate::menu::completion::set_context_in_menu_cmd(xp, command, argument, force);
}

/// The modes of the menu command `command`, by its prefix.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_menu_get_cmd_modes(command: &core::ffi::CStr, force: bool) -> i32 {
    crate::menu::parse_menu_cmd_modes_bytes(command.to_bytes(), force).0
}

/// Appends the menu entries that `path` and `modes` name to `list`.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6u_menu_get(
    path: &core::ffi::CStr,
    modes: i32,
    list: &mut crate::value::List,
) -> bool {
    crate::menu::metadata::menu_get(path, modes, list)
}

/// `reovim-command` declares these services as safe. A definition that is an `unsafe fn`, or that
/// has another signature, is not one of these function pointers.
mod safe_service_checks {
    use super::*;
    use crate::screen::upcall_exports::*;

    macro_rules! check_definitions {
        ($($name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?, $declared:ident;)*) => {
            $(const _: extern "C-unwind" fn($($ty),*) $(-> $ret)? = $name;)*
        };
    }
    reovim_command::safe_ui_services!(check_definitions);
}

#[cfg(test)]
mod tests {
    use super::build_showcmd_content;
    use crate::script::api_object::{ApiData, ApiObject};

    #[test]
    fn build_showcmd_content_handles_empty_and_non_empty() {
        let zero = ApiObject {
            kind: 2,
            data: ApiData { integer: 0 },
        };
        let mut chunk = [zero; 3];
        let mut content = [zero; 1];
        let empty = build_showcmd_content(c"", &mut chunk, &mut content);
        assert_eq!(empty.size, 0);
        assert_eq!(empty.capacity, 1);

        let non_empty = build_showcmd_content(c"dd", &mut chunk, &mut content);
        assert_eq!(non_empty.size, 1);
        assert_eq!(non_empty.capacity, 1);
        assert_eq!(chunk[0].kind, 2);
        assert_eq!(chunk[1].kind, 4);
        assert_eq!(chunk[2].kind, 2);
        assert_eq!(content[0].kind, 5);
    }
}
