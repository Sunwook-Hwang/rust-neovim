//! Ex sign parsing/completion and list traversals retain the original mutation order.
use super::*;
use crate::api::command::parse_c_atoi;
use crate::{
    text::{reovim_text_skiptowhite as end_word, reovim_text_skipwhite as white},
    value::abi_types::Exarg,
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SignExpandTarget {
    State(i32),
    Context(usize),
}

/// Pure Safe Rust classifier for `:sign` command-line completion (`set_context_in_sign_cmd`).
/// Returns `(pattern_offset_in_last, expand_target)`.
fn classify_sign_completion(cmd: i32, begin_byte: u8, last: &[u8]) -> (usize, SignExpandTarget) {
    match last.iter().position(|&b| b == b'=') {
        None => {
            let target = match cmd {
                0 => SignExpandTarget::State(1),
                3 => SignExpandTarget::State(if begin_byte.is_ascii_digit() { 2 } else { 3 }),
                1 | 2 => SignExpandTarget::State(5),
                4 | 5 => SignExpandTarget::State(4),
                _ => SignExpandTarget::Context(1),
            };
            (0, target)
        }
        Some(eq_pos) => {
            let target = match cmd {
                0 => {
                    if last.starts_with(b"texthl")
                        || last.starts_with(b"linehl")
                        || last.starts_with(b"culhl")
                        || last.starts_with(b"numhl")
                    {
                        SignExpandTarget::Context(2)
                    } else if last.starts_with(b"icon") {
                        SignExpandTarget::Context(3)
                    } else {
                        SignExpandTarget::Context(1)
                    }
                }
                3 => {
                    if last.starts_with(b"name") {
                        SignExpandTarget::State(5)
                    } else if last.starts_with(b"group") {
                        SignExpandTarget::State(6)
                    } else if last.starts_with(b"file") {
                        SignExpandTarget::Context(4)
                    } else {
                        SignExpandTarget::Context(1)
                    }
                }
                4 | 5 => {
                    if last.starts_with(b"group") {
                        SignExpandTarget::State(6)
                    } else if last.starts_with(b"file") {
                        SignExpandTarget::Context(4)
                    } else {
                        SignExpandTarget::Context(1)
                    }
                }
                _ => SignExpandTarget::Context(1),
            };
            (eq_pos + 1, target)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SignDefineArg {
    Attr { index: usize, value_offset: usize },
    Priority(i32),
}

fn parse_sign_define_arg(arg: &[u8]) -> Option<SignDefineArg> {
    const KEYS: [&[u8]; 6] = [
        b"icon=", b"text=", b"linehl=", b"texthl=", b"culhl=", b"numhl=",
    ];
    if let Some(index) = KEYS.iter().position(|prefix| arg.starts_with(prefix)) {
        return Some(SignDefineArg::Attr {
            index,
            value_offset: KEYS[index].len(),
        });
    }
    arg.strip_prefix(b"priority=")
        .map(|rest| SignDefineArg::Priority(parse_c_atoi(rest)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SignPlaceKey {
    Line,
    Name,
    Group,
    Priority,
    File,
    Buffer,
}

fn parse_sign_place_key(arg: &[u8]) -> Option<(SignPlaceKey, usize)> {
    const PREFIXES: [(&[u8], SignPlaceKey); 6] = [
        (b"line=", SignPlaceKey::Line),
        (b"name=", SignPlaceKey::Name),
        (b"group=", SignPlaceKey::Group),
        (b"priority=", SignPlaceKey::Priority),
        (b"file=", SignPlaceKey::File),
        (b"buffer=", SignPlaceKey::Buffer),
    ];
    PREFIXES
        .iter()
        .find(|(prefix, _)| arg.starts_with(prefix))
        .map(|(prefix, key)| (*key, prefix.len()))
}
unsafe fn message(code: i32, text: *const u8) {
    unsafe { show_message(code, text, ptr::null(), 0, 0, 0) }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_list_defined(sp: *const Definition) {
    unsafe {
        message(4, (*sp).name);
        if !(*sp).icon.is_null() {
            message(5, ptr::null());
            message(6, (*sp).icon);
            message(7, ptr::null());
        }
        if (*sp).text[0] != 0 {
            message(8, ptr::null());
            let mut buffer = [0u8; 64];
            describe_sign_text(buffer.as_mut_ptr(), ptr::addr_of!((*sp).text).cast());
            message(6, buffer.as_ptr());
        }
        if (*sp).priority > 0 {
            show_message(9, ptr::null(), ptr::null(), 0, 0, (*sp).priority);
        }
        for (key, id) in [
            (c" linehl=", (*sp).line),
            (c" texthl=", (*sp).highlight),
            (c" culhl=", (*sp).cursorline),
            (c" numhl=", (*sp).number),
        ] {
            if id > 0 {
                message(10, key.as_ptr().cast());
                let name =
                    highlight_group::reovim_get_highlight_name_ext(ptr::null_mut(), id - 1, false);
                message(
                    10,
                    if name.is_null() {
                        c"NONE".as_ptr().cast()
                    } else {
                        name
                    },
                );
            }
        }
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_list_by_name(name: *const u8) {
    unsafe {
        let sp = lookup(name);
        if !sp.is_null() {
            sign_list_defined(sp);
        } else {
            report_sign_error(1, name);
        }
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_list_placed(requested: *mut c_void, group: *const u8) {
    unsafe {
        use crate::marktree::iterator::*;
        let mut buffer = if requested.is_null() {
            *host_first_buffer()
        } else {
            requested
        };
        let ns = group_get_ns(group);
        message(0, ptr::null());
        while !buffer.is_null()
            && !*crate::startup::globals_retired::got_int
                .get()
                .cast_const()
                .cast::<bool>()
        {
            if buf_has_signs(buffer) {
                message(1, ptr::null());
                let name = *buffer
                    .cast::<u8>()
                    .add(super::BUFFER_NAME)
                    .cast::<*const u8>();
                message(2, name);
            }
            if ns >= 0 {
                let mut signs: Vec<crate::marktree::Key> = Vec::new();
                let mut itr = mem::zeroed();
                let t = tree(buffer);
                marktree_itr_get(t, 0, 0, &mut itr);
                while !itr.node.is_null() {
                    let mark = marktree_itr_current(&itr);
                    if mark.flags & crate::marktree::END == 0
                        && is_sign(mark)
                        && (ns == u32::MAX as i64 || ns == mark.namespace as i64)
                    {
                        signs.push(mark);
                    }
                    marktree_itr_next(t, &mut itr);
                }
                if !signs.as_slice().is_empty() {
                    signs.as_mut_slice().sort_unstable_by(|a, b| {
                        sign_row_cmp(ptr::from_ref(a).cast(), ptr::from_ref(b).cast()).cmp(&0)
                    });
                    message(1, ptr::null());
                    for (i, mark) in signs.as_slice().iter().enumerate() {
                        let sign = crate::decoration::reovim_decor_find_sign(mark_decor(*mark));
                        let name = if (*sign).sign_name.is_null() {
                            ptr::null()
                        } else {
                            sign_get_name(sign)
                        };
                        let group = if mark.namespace == 0 {
                            ptr::null()
                        } else {
                            (host_describe_namespace())(mark.namespace as i32, c"".as_ptr().cast())
                        };
                        show_message(
                            3,
                            name,
                            group,
                            (mark.pos.row + 1) as i64,
                            mark.id,
                            (*sign).priority as i32,
                        );
                        if i + 1 < signs.as_slice().len() {
                            message(1, ptr::null());
                        }
                    }
                }
            }
            if !requested.is_null() {
                return;
            }
            buffer = *buffer
                .cast::<u8>()
                .add(super::BUFFER_NEXT)
                .cast::<*mut c_void>();
        }
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn sign_define_cmd(name: *const u8, mut line: *mut u8) {
    unsafe {
        let mut attrs = [ptr::null_mut(); 6];
        let mut priority = -1;
        loop {
            let arg = white(line);
            if *arg == 0 {
                break;
            }
            line = crate::text::reovim_text_skip_escaped(arg);
            match parse_sign_define_arg(CStr::from_ptr(arg.cast()).to_bytes()) {
                Some(SignDefineArg::Attr {
                    index,
                    value_offset,
                }) => {
                    attrs[index] = arg.add(value_offset);
                }
                Some(SignDefineArg::Priority(p)) => {
                    priority = p;
                }
                None => {
                    report_sign_error(9, arg);
                    return;
                }
            }
            if *line == 0 {
                break;
            }
            *line = 0;
            line = line.add(1);
        }
        sign_define_by_name(
            name, attrs[0], attrs[1], attrs[2], attrs[3], attrs[4], attrs[5], priority,
        );
    }
}
/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn sign_place_cmd(
    buffer: *mut c_void,
    line: i32,
    name: *const u8,
    id: i32,
    group: *const u8,
    priority: i32,
) {
    unsafe {
        let empty_group = !group.is_null() && *group == 0;
        if id <= 0 {
            if line >= 0 || !name.is_null() || empty_group {
                report_sign_error(4, ptr::null());
            } else {
                sign_list_placed(buffer, group);
            }
        } else {
            if name.is_null() || buffer.is_null() || empty_group {
                report_sign_error(4, ptr::null());
                return;
            }
            let mut uid = id as u32;
            sign_place(&mut uid, group, name, buffer, line, priority);
        }
    }
}
/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn sign_unplace_cmd(
    mut buffer: *mut c_void,
    mut line: i32,
    name: *const u8,
    id: i32,
    group: *const u8,
) {
    unsafe {
        if line >= 0 || !name.is_null() || (!group.is_null() && *group == 0) {
            report_sign_error(4, ptr::null());
            return;
        }
        if id == -1 {
            let w = *crate::value::window::host::current_win();
            line = (*w
                .cast::<u8>()
                .add(crate::value::window::host::win_cursor())
                .cast::<value::mbyte::Position>())
            .line;
            buffer = *w
                .cast::<u8>()
                .add(crate::value::window::WIN_BUFFER)
                .cast::<*mut c_void>();
        }
        if sign_unplace(buffer, id.max(0), group, line) == 0 && line > 0 {
            report_sign_error(7, ptr::null());
        }
    }
}
/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn sign_jump_cmd(
    buffer: *mut c_void,
    line: i32,
    name: *const u8,
    id: i32,
    group: *const u8,
) {
    unsafe {
        if name.is_null() && group.is_null() && id == -1 {
            report_sign_error(8, ptr::null());
            return;
        }
        if buffer.is_null() || (!group.is_null() && *group == 0) || line >= 0 || !name.is_null() {
            report_sign_error(4, ptr::null());
            return;
        }
        sign_jump(id, group, buffer);
    }
}
/// # Safety
/// Arguments and host retain Native buffer/sign ownership and iterator validity.
pub unsafe extern "C" fn parse_sign_cmd_args(
    cmd: i32,
    mut arg: *mut u8,
    name: *mut *mut u8,
    id: *mut i32,
    group: *mut *mut u8,
    priority: *mut i32,
    buffer: *mut *mut c_void,
    line: *mut i32,
) -> i32 {
    unsafe {
        let original = arg;
        let mut filename = ptr::null_mut();
        let mut has_line = false;
        if (*arg).is_ascii_digit() {
            let (val, consumed) = reovim_base::text::getdigits_i32_bytes(
                CStr::from_ptr(arg.cast()).to_bytes(),
                true,
                0,
            );
            *id = val;
            arg = arg.add(consumed);
            if !matches!(*arg, b' ' | b'\t' | 0) {
                *id = -1;
                arg = original;
            } else {
                arg = white(arg);
            }
        }
        while *arg != 0 {
            let arg_bytes = CStr::from_ptr(arg.cast()).to_bytes();
            if *arg == b'*' && cmd == 4 {
                if *id != -1 {
                    report_sign_error(4, ptr::null());
                    return 0;
                }
                *id = -2;
                arg = end_word(arg.add(1));
            } else if let Some((key, prefix_len)) = parse_sign_place_key(arg_bytes) {
                arg = arg.add(prefix_len);
                match key {
                    SignPlaceKey::Line => {
                        *line = parse_c_atoi(CStr::from_ptr(arg.cast()).to_bytes());
                        arg = end_word(arg);
                        has_line = true;
                    }
                    SignPlaceKey::Name => {
                        let mut p = arg;
                        arg = end_word(arg);
                        if *arg != 0 {
                            *arg = 0;
                            arg = arg.add(1);
                        }
                        while *p == b'0' && *p.add(1) != 0 {
                            p = p.add(1);
                        }
                        *name = p;
                    }
                    SignPlaceKey::Group => {
                        *group = arg;
                        arg = end_word(arg);
                        if *arg != 0 {
                            *arg = 0;
                            arg = arg.add(1);
                        }
                    }
                    SignPlaceKey::Priority => {
                        *priority = parse_c_atoi(CStr::from_ptr(arg.cast()).to_bytes());
                        arg = end_word(arg);
                    }
                    SignPlaceKey::File => {
                        filename = arg;
                        *buffer = value::window::reovim_buflist_findname_exp(arg);
                        break;
                    }
                    SignPlaceKey::Buffer => {
                        filename = arg;
                        let (nr, consumed) = reovim_base::text::getdigits_i32_bytes(
                            CStr::from_ptr(arg.cast()).to_bytes(),
                            true,
                            0,
                        );
                        arg = arg.add(consumed);
                        *buffer = value::window::reovim_buflist_findnr(nr);
                        if *white(arg) != 0 {
                            report_sign_error(10, arg);
                        }
                        break;
                    }
                }
            } else {
                report_sign_error(4, ptr::null());
                return 0;
            }
            arg = white(arg);
        }
        if !filename.is_null() && (*buffer).is_null() {
            report_sign_error(11, filename);
            return 0;
        }
        if filename.is_null() && ((cmd == 3 && has_line) || cmd == 5) {
            let w = *crate::value::window::host::current_win();
            *buffer = *w
                .cast::<u8>()
                .add(crate::value::window::WIN_BUFFER)
                .cast::<*mut c_void>();
        }
        1
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn ex_sign(ex: *mut Exarg) {
    unsafe {
        let mut arg = (*ex).arg;
        let mut p = end_word(arg);
        let index = sign_cmd_idx(arg, p);
        if index == 6 {
            report_sign_error(12, arg);
            return;
        }
        arg = white(p);
        if index <= 2 {
            if index == 2 && *arg == 0 {
                let mut i = 0;
                while i < (*host_names()).set.hash.keys {
                    let sp = *(*host_names())
                        .values
                        .cast::<*mut Definition>()
                        .add(i as usize);
                    sign_list_defined(sp);
                    i += 1;
                }
            } else if *arg == 0 {
                report_sign_error(13, ptr::null());
            } else {
                p = end_word(arg);
                if *p != 0 {
                    *p = 0;
                    p = p.add(1);
                }
                while *arg == b'0' && *arg.add(1) != 0 {
                    arg = arg.add(1);
                }
                match index {
                    0 => sign_define_cmd(arg, p),
                    2 => sign_list_by_name(arg),
                    _ => {
                        sign_undefine_by_name(arg);
                    }
                }
            }
        } else {
            let mut id = -1;
            let mut line = -1;
            let mut name = ptr::null_mut();
            let mut group = ptr::null_mut();
            let mut priority = -1;
            let mut buffer = ptr::null_mut();
            if parse_sign_cmd_args(
                index,
                arg,
                &mut name,
                &mut id,
                &mut group,
                &mut priority,
                &mut buffer,
                &mut line,
            ) == 0
            {
                return;
            }
            match index {
                3 => sign_place_cmd(buffer, line, name, id, group, priority),
                4 => sign_unplace_cmd(buffer, line, name, id, group),
                5 => sign_jump_cmd(buffer, line, name, id, group),
                _ => {}
            }
        }
    }
}
/// Pure Safe Rust lookup table for static `:sign` completion states (`0..=4`).
fn sign_expand_static_entry(state: i32, index: i32) -> Option<&'static CStr> {
    let table: &[&CStr] = match state {
        0 => &[
            c"define",
            c"undefine",
            c"list",
            c"place",
            c"unplace",
            c"jump",
        ],
        1 => &[
            c"culhl=",
            c"icon=",
            c"linehl=",
            c"numhl=",
            c"text=",
            c"texthl=",
            c"priority=",
        ],
        2 => &[
            c"line=",
            c"name=",
            c"group=",
            c"priority=",
            c"file=",
            c"buffer=",
        ],
        3 | 4 => &[c"group=", c"file=", c"buffer="],
        _ => return None,
    };
    usize::try_from(index)
        .ok()
        .and_then(|i| table.get(i).copied())
}

/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn get_sign_name(_expand: *mut c_void, index: i32) -> *mut u8 {
    match sign_expand_state() {
        state @ 0..=4 => sign_expand_static_entry(state, index)
            .map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast()),
        state @ (5 | 6) => {
            // SAFETY: Dynamic sign/group completion queries the main-thread sign registries.
            unsafe {
                if state == 5 {
                    get_nth_sign_name(index)
                } else {
                    get_nth_sign_group_name(index)
                }
            }
        }
        _ => ptr::null_mut(),
    }
}
/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn set_context_in_sign_cmd(expand: *mut c_void, arg: *mut u8) {
    unsafe {
        let context = expand
            .cast::<u8>()
            .add(host_expand_offsets()[0])
            .cast::<i32>();
        let pattern = expand
            .cast::<u8>()
            .add(host_expand_offsets()[1])
            .cast::<*mut u8>();
        *context = host_expand_contexts()[0];
        set_sign_expand_state(0);
        *pattern = arg;
        let end = end_word(arg);
        if *end == 0 {
            return;
        }
        let cmd = sign_cmd_idx(arg, end);
        let begin = white(end);
        let mut p = begin;
        let mut last;
        loop {
            p = white(p);
            last = p;
            p = end_word(p);
            if *p == 0 {
                break;
            }
        }
        let last_bytes = CStr::from_ptr(last.cast()).to_bytes();
        let (pattern_offset, target) = classify_sign_completion(cmd, *begin, last_bytes);
        *pattern = last.add(pattern_offset);
        match target {
            SignExpandTarget::State(state) => set_sign_expand_state(state),
            SignExpandTarget::Context(idx) => *context = host_expand_contexts()[idx],
        }
    }
}

#[cfg(test)]
mod signs_commands_safe_tests {
    use super::{SignExpandTarget, classify_sign_completion};

    #[test]
    fn classify_sign_completion_covers_define_place_and_unplace() {
        assert_eq!(
            classify_sign_completion(0, b'x', b"texthl=Error"),
            (7, SignExpandTarget::Context(2))
        );
        assert_eq!(
            classify_sign_completion(0, b'x', b"icon=foo"),
            (5, SignExpandTarget::Context(3))
        );
        assert_eq!(
            classify_sign_completion(0, b'x', b"other=1"),
            (6, SignExpandTarget::Context(1))
        );
        assert_eq!(
            classify_sign_completion(0, b'x', b"mySign"),
            (0, SignExpandTarget::State(1))
        );
        assert_eq!(
            classify_sign_completion(3, b'1', b"name=foo"),
            (5, SignExpandTarget::State(5))
        );
        assert_eq!(
            classify_sign_completion(3, b'1', b"group=g"),
            (6, SignExpandTarget::State(6))
        );
        assert_eq!(
            classify_sign_completion(3, b'1', b"file=a.rs"),
            (5, SignExpandTarget::Context(4))
        );
        assert_eq!(
            classify_sign_completion(3, b'1', b"123"),
            (0, SignExpandTarget::State(2))
        );
        assert_eq!(
            classify_sign_completion(3, b'a', b"abc"),
            (0, SignExpandTarget::State(3))
        );
        assert_eq!(
            classify_sign_completion(4, b'a', b"group=g"),
            (6, SignExpandTarget::State(6))
        );
        assert_eq!(
            classify_sign_completion(5, b'a', b"file=x"),
            (5, SignExpandTarget::Context(4))
        );
    }

    #[test]
    fn sign_expand_static_entry_bounds_and_tables() {
        assert_eq!(super::sign_expand_static_entry(0, 0), Some(c"define"));
        assert_eq!(super::sign_expand_static_entry(0, 5), Some(c"jump"));
        assert_eq!(super::sign_expand_static_entry(0, 6), None);
        assert_eq!(super::sign_expand_static_entry(0, -1), None);
        assert_eq!(super::sign_expand_static_entry(1, 6), Some(c"priority="));
        assert_eq!(super::sign_expand_static_entry(2, 0), Some(c"line="));
        assert_eq!(super::sign_expand_static_entry(3, 2), Some(c"buffer="));
        assert_eq!(super::sign_expand_static_entry(4, 2), Some(c"buffer="));
        assert_eq!(super::sign_expand_static_entry(99, 0), None);
    }
}
