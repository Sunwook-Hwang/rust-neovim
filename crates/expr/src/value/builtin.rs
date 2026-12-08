//! Evaluator builtin bodies use typed Native editor services.
use super::*;
use crate::value::expression::safe_tv;
use builtin_funcs_retired as bfr;
use core::ffi::CStr;
use reovim_features::safe_facade::TypvalKind;
use reovim_features::safe_facade::TypvalRef;
use reovim_state::typed_refs::{
    FieldOffset, LiveBuffer, LiveWinInfo, LiveWindow, MemfileTag, buf, win, wininfo,
};

#[repr(C)]
#[derive(Clone, Copy)]
struct XfMark {
    mark: reovim_base::Mark,
    fname: *mut u8,
}

const _: () = {
    assert!(size_of::<reovim_base::Mark>() == 40);
    assert!(size_of::<XfMark>() == 48);
    assert!(offset_of!(reovim_base::Mark, position) == 0);
    assert!(offset_of!(reovim_base::Mark, number) == 12);
    assert!(offset_of!(XfMark, fname) == 40);
};

const MEMFILE_FNAME: FieldOffset<MemfileTag, *mut u8> = FieldOffset::new(0);
const SEARCH_KEEP: i32 = 0x400;
const COMMAND_MODE: i32 = 8;

#[derive(Clone, Copy, Default)]
struct StateFlags {
    stuff_nonempty: bool,
    op_pending: bool,
    autocmd_busy: bool,
    compl_active: bool,
    unsafe_state: bool,
    callback_depth: i32,
    scrolled: bool,
}

fn push_state_char(out: &mut Vec<u8>, include: Option<&[u8]>, ch: u8) {
    if include.is_none_or(|filter| filter.contains(&ch)) {
        out.push(ch);
    }
}

fn build_state_bytes(include: Option<&[u8]>, flags: StateFlags) -> Vec<u8> {
    let mut out = Vec::with_capacity(12);
    if flags.stuff_nonempty {
        push_state_char(&mut out, include, b'm');
    }
    if flags.op_pending {
        push_state_char(&mut out, include, b'o');
    }
    if flags.autocmd_busy {
        push_state_char(&mut out, include, b'x');
    }
    if flags.compl_active {
        push_state_char(&mut out, include, b'a');
    }
    if flags.unsafe_state {
        push_state_char(&mut out, include, b'S');
    }
    for _ in 0..flags.callback_depth.clamp(0, 3) {
        push_state_char(&mut out, include, b'c');
    }
    if flags.scrolled {
        push_state_char(&mut out, include, b's');
    }
    out
}

fn read_state_flags() -> StateFlags {
    // SAFETY: Queries main-thread input/completion/message globals and upcalls.
    let (stuff_nonempty, op_pending, compl_active, unsafe_state, scrolled) = unsafe {
        (
            !(crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_empty()
                && *bfr::typebuf_length() == 0
                && crate::value::expression::evaluator::funcs_retired::native::using_script() == 0),
            crate::upcalls_l5_input::reovim_upcall_l5i_nm_op_pending(),
            crate::value::expression::evaluator::funcs_retired::native::ins_compl_active(),
            !crate::value::expression::evaluator::funcs_retired::native::get_was_safe_state(),
            *bfr::message_scrolled() > 0,
        )
    };
    StateFlags {
        stuff_nonempty,
        op_pending,
        autocmd_busy: reovim_base::editor_globals::autocmd_busy() != 0,
        compl_active,
        unsafe_state,
        callback_depth: crate::value::expression::evaluator::lifecycle::get_callback_depth(),
        scrolled,
    }
}

pub(crate) fn reovim_builtin_serverstart(args: &mut [Value], ret: &mut Value) {
    ValueMut::from_value(ret).set_empty_string();
    if args
        .first()
        .is_some_and(|arg0| TypvalRef::from_ref(arg0).kind() != TypvalKind::String)
    {
        safe_tv::emit_error(c"E474: Invalid argument");
        return;
    }
    if safe_tv::is_secure() {
        return;
    }
    let arg_address = args
        .first()
        .map(|arg0| crate::value::duplicate_bytes(safe_tv::get_string(arg0).to_bytes()));
    // SAFETY: `ret` is a valid reference on the editor main thread; server RPC C FFI owns address strings.
    unsafe {
        let address = arg_address
            .unwrap_or_else(|| crate::event::server::reovim_server_address_new(ptr::null()));
        let result = crate::event::server::reovim_server_start(address);
        crate::allocation::xfree(address.cast());
        if result != 0 {
            bfr::builtin_server_error(result);
            return;
        }
        let mut count = 0;
        let addresses = crate::event::server::reovim_server_address_list(&mut count);
        let list = if count > 0 && !addresses.is_null() {
            core::slice::from_raw_parts(addresses, count)
        } else {
            &[]
        };
        if let Some((&last, rest)) = list.split_last() {
            ValueMut::from_value(ret).set_owned_string(last);
            for &entry in rest {
                crate::allocation::xfree(entry.cast());
            }
        }
        crate::allocation::xfree(addresses.cast());
    }
}

pub(crate) fn reovim_builtin_serverstop(args: &mut [Value], ret: &mut Value) {
    if TypvalRef::from_ref(&args[0]).kind() != TypvalKind::String {
        safe_tv::emit_error(c"E474: Invalid argument");
        return;
    }
    safe_tv::set_number(ret, 0);
    if safe_tv::is_secure() {
        return;
    }
    let Some(addr) = TypvalRef::from_ref(&args[0]).as_str_ptr() else {
        return;
    };
    // SAFETY: `addr` is a NUL-terminated server endpoint string on the editor main thread.
    let stopped = unsafe { crate::event::server::reovim_server_stop(addr, false) };
    safe_tv::set_number(ret, i64::from(stopped));
}

pub(crate) fn reovim_builtin_state(args: &mut [Value], ret: &mut Value) {
    let include = args
        .first()
        .map(|arg0| safe_tv::get_string(arg0).to_bytes());
    let bytes = build_state_bytes(include, read_state_flags());
    if bytes.is_empty() {
        ValueMut::from_value(ret).set_empty_string();
    } else {
        safe_tv::set_string_bytes(ret, &bytes);
    }
}

fn dict_add_cstr(dict: &mut DictMut<'_>, key: &[u8], value: &CStr) {
    // SAFETY: `dict` is a live `DictMut`, `key` is a valid byte slice, and `value` is a NUL-terminated CStr.
    unsafe {
        reovim_tv_dict_add_str_len(
            dict.as_ptr(),
            key.as_ptr(),
            key.len(),
            value.as_ptr().cast(),
            -1,
        );
    }
}

pub(crate) fn reovim_builtin_getcharsearch(ret: &mut Value) {
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut dict) = ret_val.alloc_dict() else {
        return;
    };
    // SAFETY: `last_csearch*` query main-thread search globals and return a NUL-terminated static/owned string.
    let (ch, forward, until) = unsafe {
        let ptr = crate::value::expression::evaluator::funcs_retired::native::last_csearch();
        let ch = if ptr.is_null() {
            c""
        } else {
            CStr::from_ptr(ptr.cast())
        };
        (
            ch,
            i64::from(
                crate::value::expression::evaluator::funcs_retired::native::last_csearch_forward(),
            ),
            i64::from(
                crate::value::expression::evaluator::funcs_retired::native::last_csearch_until(),
            ),
        )
    };
    dict_add_cstr(&mut dict, b"char", ch);
    dict.add_number(b"forward", forward);
    dict.add_number(b"until", until);
}

pub(crate) fn reovim_builtin_searchdecl(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, 1);
    let name = safe_tv::get_string_checked(&args[0]);
    let mut local = true;
    let mut block = false;
    let mut error = false;
    if let Some(arg1) = args.get(1) {
        let (n, err) = safe_tv::get_number_checked(arg1);
        error = err;
        local = n == 0;
        if !error && let Some(arg2) = args.get(2) {
            let (n, err) = safe_tv::get_number_checked(arg2);
            error = err;
            block = n != 0;
        }
    }
    if !error && let Some(name) = name {
        // SAFETY: `name` is a valid NUL-terminated CStr on the editor main thread.
        let found = unsafe {
            crate::value::expression::evaluator::funcs_retired::native::find_decl(
                name.as_ptr().cast_mut().cast(),
                name.to_bytes().len(),
                local,
                block,
                SEARCH_KEEP,
            )
        };
        safe_tv::set_number(ret, i64::from(!found));
    }
}

pub(crate) fn reovim_builtin_taglist(args: &mut [Value], ret: &mut Value) {
    let pattern = safe_tv::get_string(&args[0]);
    safe_tv::set_number(ret, 0);
    if pattern.to_bytes().is_empty() {
        return;
    }
    let filename = args.get(1).map(safe_tv::get_string);
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut list) = ret_val.alloc_list(-1) else {
        return;
    };
    // SAFETY: `list`, `pattern`, and `filename` are valid main-thread pointers for `get_tags`.
    unsafe {
        crate::value::expression::evaluator::funcs_retired::native::get_tags(
            list.as_ptr(),
            pattern.as_ptr().cast_mut().cast(),
            filename.map_or(ptr::null_mut(), |f| f.as_ptr().cast_mut().cast()),
        );
    }
}

fn mode_bytes(raw: &[u8; 4], full: bool) -> &[u8] {
    let bounded = if full { &raw[..] } else { &raw[..1] };
    let len = bounded
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(bounded.len());
    &bounded[..len]
}

pub(crate) fn reovim_builtin_mode(args: &mut [Value], ret: &mut Value) {
    let mut buffer = [0u8; 4];
    // SAFETY: `buffer` is a 4-byte writable buffer for `get_mode`.
    unsafe {
        crate::value::expression::evaluator::funcs_retired::native::get_mode(buffer.as_mut_ptr());
    }
    let full = args.first().is_some_and(safe_tv::is_non_zero);
    safe_tv::set_string_bytes(ret, mode_bytes(&buffer, full));
}

pub(crate) fn reovim_builtin_debugbreak(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, 0);
    let pid = TypvalRef::from_ref(&args[0]).get_number_or_minus_one() as i32;
    if pid == 0 {
        safe_tv::emit_error(c"E474: Invalid argument");
        return;
    }
    #[cfg(windows)]
    if bfr::builtin_debugbreak_windows(pid) {
        safe_tv::set_number(ret, 1);
    }
    #[cfg(not(windows))]
    {
        bfr::builtin_interrupt_process(pid);
    }
}

pub(crate) fn reovim_builtin_init_srand(output: &mut u32) {
    let mut bytes = [0u8; 4];
    if bfr::builtin_random(&mut bytes) == 0 {
        *output = u32::from_ne_bytes(bytes);
    } else {
        *output = (crate::runtime_rs::uv::os::hrtime_ns() as u32)
            ^ (crate::environment::reovim_os_get_pid() as u32);
    }
}

pub(crate) fn reovim_builtin_changenr(ret: &mut Value) {
    let seq =
        crate::value::window::host::curbuf_live().map_or(0, |buf_ref| buf_ref.read(buf::U_SEQ_CUR));
    safe_tv::set_number(ret, i64::from(seq));
}

pub(crate) fn reovim_builtin_did_filetype(ret: &mut Value) {
    let did = crate::value::window::host::curbuf_live()
        .is_some_and(|buf_ref| buf_ref.read(buf::DID_FILETYPE));
    safe_tv::set_number(ret, i64::from(did));
}

pub(crate) fn reovim_builtin_eventhandler(ret: &mut Value) {
    safe_tv::set_number(ret, reovim_base::editor_globals::vgetc_busy() as i64);
}

pub(crate) fn reovim_builtin_foreground(_args: *mut Value, _ret: *mut Value) {}

pub(crate) fn reovim_builtin_getfontname(ret: &mut Value) {
    ValueMut::from_value(ret).set_empty_string();
}

pub(crate) fn reovim_builtin_pumvisible(ret: &mut Value) {
    // SAFETY: `pum_visible` queries main-thread popup-menu state.
    if unsafe { crate::value::expression::evaluator::funcs_retired::native::pum_visible() } {
        safe_tv::set_number(ret, 1);
    }
}

pub(crate) fn reovim_builtin_wildmenumode(ret: &mut Value) {
    // SAFETY: `wild_menu`, `state`, and `reovim_cmdline_pum_active` query main-thread editor globals.
    let active = unsafe {
        *bfr::wild_menu() != 0
            || (*bfr::state() & COMMAND_MODE != 0 && crate::completion::reovim_cmdline_pum_active())
    };
    if active {
        safe_tv::set_number(ret, 1);
    }
}

pub(crate) fn reovim_builtin_wordcount(ret: &mut Value) {
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut dict) = ret_val.alloc_dict() else {
        return;
    };
    // SAFETY: `dict` is a freshly allocated `Dict` on the editor main thread.
    unsafe {
        crate::value::expression::evaluator::funcs_retired::native::cursor_pos_info(
            dict.as_ptr().cast(),
        );
    }
}

pub(crate) fn reovim_builtin_pum_getpos(ret: &mut Value) {
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut dict) = ret_val.alloc_dict() else {
        return;
    };
    // SAFETY: `dict` is a freshly allocated `Dict` on the editor main thread.
    unsafe {
        crate::value::expression::evaluator::funcs_retired::native::pum_set_event_info(
            dict.as_ptr(),
        );
    }
}

pub(crate) fn reovim_builtin_swapfilelist(ret: &mut Value) {
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut list) = ret_val.alloc_list(-1) else {
        return;
    };
    bfr::reovim_builtin_swap_names(&mut list);
}

pub(crate) fn reovim_builtin_swapinfo(args: &mut [Value], ret: &mut Value) {
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut dict) = ret_val.alloc_dict() else {
        return;
    };
    let path = safe_tv::get_string(&args[0]);
    // SAFETY: `path` is a valid NUL-terminated CStr and `dict` is a live `Dict`.
    unsafe {
        crate::value::expression::evaluator::funcs_retired::native::swapfile_dict(
            path.as_ptr().cast(),
            dict.as_ptr(),
        );
    }
}

struct JumpEntry<'a> {
    position: mbyte::Position,
    bufnr: i32,
    filename: Option<&'a CStr>,
}

fn append_mark_dict(
    list: &mut ListMut<'_>,
    position: mbyte::Position,
    jump: Option<(i32, Option<&CStr>)>,
) {
    let Some(mut dict) = DictMut::alloc() else {
        return;
    };
    dict.add_number(b"lnum", position.line as i64);
    dict.add_number(b"col", position.col as i64);
    dict.add_number(b"coladd", position.extra as i64);
    if let Some((bufnr, filename)) = jump {
        dict.add_number(b"bufnr", i64::from(bufnr));
        if let Some(filename) = filename {
            dict_add_cstr(&mut dict, b"filename", filename);
        }
    }
    list.append_dict(dict);
}

fn read_jumplist<'a>(win_ref: LiveWindow<'a>) -> Vec<JumpEntry<'a>> {
    let count = usize::try_from(win_ref.read(win::JUMPLIST_LEN)).unwrap_or(0);
    if count == 0 {
        return Vec::new();
    }
    let jumplist_base = win_ref.field_ptr(win::JUMPLIST).cast::<XfMark>();
    // SAFETY: `w_jumplist` holds `w_jumplistlen` initialized `xfmark_T` (`XfMark`) entries with NUL-terminated `fname`.
    unsafe {
        core::slice::from_raw_parts(jumplist_base, count)
            .iter()
            .filter(|entry| entry.mark.position.line != 0)
            .map(|entry| JumpEntry {
                position: entry.mark.position,
                bufnr: entry.mark.number,
                filename: (!entry.fname.is_null()).then(|| CStr::from_ptr(entry.fname.cast())),
            })
            .collect()
    }
}

fn read_change_marks(buf_ref: LiveBuffer<'_>, change_count: i32) -> &[reovim_base::Mark] {
    let count = usize::try_from(change_count).unwrap_or(0);
    if count == 0 {
        return &[];
    }
    let marks_base = buf_ref
        .field_ptr(buf::CHANGE_MARKS)
        .cast::<reovim_base::Mark>();
    // SAFETY: `b_changelist` holds `b_changelistlen` initialized `fmark_T` (`reovim_base::Mark`) entries.
    unsafe { core::slice::from_raw_parts(marks_base, count) }
}

pub(crate) fn reovim_builtin_getmarklist(args: &mut [Value], ret: &mut Value) {
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut list) = ret_val.alloc_list(-3) else {
        return;
    };
    let Some(arg0) = args.first_mut() else {
        // SAFETY: `list` is a freshly allocated `List` on the editor main thread.
        unsafe {
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_get_global_marks(list.as_ptr().cast());
        }
        return;
    };
    let Some(buf_ref) = bfr::reovim_builtin_find_buffer(arg0, false) else {
        return;
    };
    // SAFETY: `buf_ref` is a live buffer handle and `list` is a freshly allocated `List`.
    unsafe {
        crate::upcalls_l5_edit::reovim_upcall_l5e_m_get_buf_local_marks(
            buf_ref.as_ptr(),
            list.as_ptr().cast(),
        );
    }
}

pub(crate) fn reovim_builtin_getjumplist(args: &mut [Value], ret: &mut Value) {
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut outer) = ret_val.alloc_list(-3) else {
        return;
    };
    let mut unknown0 = Value::unknown();
    let mut unknown1 = Value::unknown();
    let (arg0, arg1) = match args {
        [] => (&mut unknown0, &mut unknown1),
        [a0] => (a0, &mut unknown1),
        [a0, a1, ..] => (a0, a1),
    };
    // SAFETY: `arg0`/`arg1` are live `Value` refs; `find_tabwin` returns null or a live `win_T*` on the main thread.
    let Some(win_ref) = (unsafe {
        let window = crate::value::window::reovim_find_tabwin(arg0, arg1);
        let Some(win_ref) = LiveWindow::from_raw(window) else {
            return;
        };
        crate::upcalls_l5_edit::reovim_upcall_l5e_m_cleanup_jumplist(win_ref.as_ptr(), true);
        Some(win_ref)
    }) else {
        return;
    };
    let jump_len = win_ref.read(win::JUMPLIST_LEN);
    let jump_idx = win_ref.read(win::JUMPLIST_IDX);
    let Some(mut list) = outer.append_new_list(jump_len as isize) else {
        return;
    };
    for entry in read_jumplist(win_ref) {
        append_mark_dict(
            &mut list,
            entry.position,
            Some((entry.bufnr, entry.filename)),
        );
    }
    outer.append_number(i64::from(jump_idx));
}

fn find_win_change_index(buf_ref: LiveBuffer<'_>, win_ptr: *mut c_void, default: i32) -> i32 {
    let info_len = buf_ref.read(buf::INFOS_SIZE);
    let info_items = buf_ref.read(buf::INFOS_ITEMS).cast::<*mut c_void>();
    if info_len == 0 || info_items.is_null() {
        return default;
    }
    // SAFETY: `b_wininfo` holds `info_len` live `wininfo_T*` pointers on the editor main thread.
    unsafe {
        let infos = core::slice::from_raw_parts(info_items, info_len);
        for &raw_info in infos {
            if let Some(info) = LiveWinInfo::from_raw(raw_info)
                && info.read(wininfo::WINDOW) == win_ptr
            {
                return info.read(wininfo::CHANGE);
            }
        }
    }
    default
}

pub(crate) fn reovim_builtin_getchangelist(args: &mut [Value], ret: &mut Value) {
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut outer) = ret_val.alloc_list(2) else {
        return;
    };
    let buf_ref = if let Some(arg0) = args.first_mut() {
        let _ = ValueRef::from_value(arg0).number_strict();
        reovim_base::editor_globals::add_emsg_off(1);
        let found = bfr::reovim_builtin_find_buffer(arg0, false);
        reovim_base::editor_globals::add_emsg_off(-1);
        found
    } else {
        crate::value::window::host::curbuf_live()
    };
    let Some(buf_ref) = buf_ref else {
        return;
    };
    let change_count = buf_ref.read(buf::CHANGE_COUNT);
    let change_index = match crate::value::window::host::curwin_live() {
        Some(win_ref) if buf_ref.as_ptr() == win_ref.read(win::BUFFER) => {
            win_ref.read(win::CHANGELIST_INDEX)
        }
        Some(win_ref) => find_win_change_index(buf_ref, win_ref.as_ptr(), change_count),
        None => change_count,
    };
    let Some(mut list) = outer.append_new_list(change_count as isize) else {
        return;
    };
    for mark in read_change_marks(buf_ref, change_count) {
        if mark.position.line != 0 {
            append_mark_dict(&mut list, mark.position, None);
        }
    }
    outer.append_number(i64::from(change_index));
}

pub(crate) fn reovim_builtin_swapname(args: &mut [Value], ret: &mut Value) {
    ValueMut::from_value(ret).set_empty_string();
    if let Some(buf_ref) = bfr::reovim_builtin_find_buffer(&mut args[0], false)
        && let Some(mf) = buf_ref.read_linked::<MemfileTag>(buf::MEMFILE)
        && !mf.read(MEMFILE_FNAME).is_null()
    {
        safe_tv::set_string_bytes(ret, mf.read_cstr_bytes(MEMFILE_FNAME));
    }
}

fn build_block_bytes(start: usize, text: &[u8], end: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(start + text.len() + end);
    out.resize(start, b' ');
    out.extend_from_slice(text);
    out.resize(out.len() + end, b' ');
    out
}

pub(crate) fn reovim_builtin_block_string(
    block: &crate::value::abi_types::BlockDefinition,
) -> crate::decoration::ApiString {
    let start = usize::try_from(block.start_spaces).unwrap_or(0);
    let end = usize::try_from(block.end_spaces).unwrap_or(0);
    let length = usize::try_from(block.text_length).unwrap_or(0);
    let text = if length == 0 || block.text.is_null() {
        &[]
    } else {
        // SAFETY: `block.text` is non-null and valid for `length` readable bytes.
        unsafe { core::slice::from_raw_parts(block.text, length) }
    };
    let bytes = build_block_bytes(start, text, end);
    let size = bytes.len();
    let data = crate::value::duplicate_bytes(&bytes);
    crate::decoration::ApiString { data, size }
}

struct ScopedValue(Value);

impl Drop for ScopedValue {
    fn drop(&mut self) {
        safe_tv::clear_val(&mut self.0);
    }
}

pub(crate) fn reovim_builtin_region_range(
    result: &mut Value,
    first: mbyte::Position,
    last: mbyte::Position,
) {
    if safe_tv::is_null_container(result, LIST) {
        return;
    }
    let bufnr = crate::value::window::host::curbuf_live()
        .map_or(0, |buf_ref| i64::from(buf_ref.read(buf::NUMBER)));
    let mut pair_val = ScopedValue(Value::unknown());
    {
        let mut pair_out = ValueMut::from_value(&mut pair_val.0);
        let Some(mut pair) = pair_out.alloc_list(2) else {
            return;
        };
        for position in [first, last] {
            if let Some(mut entry) = pair.append_new_list(4) {
                entry.append_number(bufnr);
                entry.append_number(position.line as i64);
                entry.append_number(position.col as i64);
                entry.append_number(position.extra as i64);
            }
        }
    }
    let _ = safe_tv::list_insert_at(result, &pair_val.0, None);
}

#[path = "builtin_funcs_retired.rs"]
pub(crate) mod builtin_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{StateFlags, build_block_bytes, build_state_bytes, mode_bytes};

    #[test]
    fn build_state_bytes_formats_flags_and_respects_filter() {
        let all = StateFlags {
            stuff_nonempty: true,
            op_pending: true,
            autocmd_busy: true,
            compl_active: true,
            unsafe_state: true,
            callback_depth: 5,
            scrolled: true,
        };
        assert_eq!(build_state_bytes(None, all), b"moxaScccs");
        assert_eq!(build_state_bytes(Some(b"xc"), all), b"xccc");
        assert_eq!(build_state_bytes(Some(b""), all), b"");
        assert_eq!(build_state_bytes(None, StateFlags::default()), b"");
    }

    #[test]
    fn mode_bytes_truncates_unless_full_and_stops_at_nul() {
        let buf = *b"no\0\0";
        assert_eq!(mode_bytes(&buf, false), b"n");
        assert_eq!(mode_bytes(&buf, true), b"no");
        assert_eq!(mode_bytes(&[0, b'x', 0, 0], false), b"");
        assert_eq!(mode_bytes(b"cv\x16x", true), b"cv\x16x");
    }

    #[test]
    fn build_block_bytes_pads_around_text() {
        assert_eq!(build_block_bytes(2, b"abc", 3), b"  abc   ");
        assert_eq!(build_block_bytes(0, b"", 0), b"");
        assert_eq!(build_block_bytes(1, b"", 2), b"   ");
    }
}
