//! Ex address domains and count parsing borrow live Native state.
pub use crate::value::abi_types::Exarg;
use crate::{
    allocation::{reovim_xcalloc, reovim_xfree},
    storage::buffer::{BufferTypeKind, buffer_type_live},
    text::reovim_text_skipwhite,
    value::expression::text::reovim_getdigits_int32,
};
use core::{
    ffi::{CStr, c_void},
    iter, mem, ptr, slice,
};
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, alist, win};

#[inline(always)]
pub(crate) fn first_buffer() -> *mut *mut c_void {
    crate::startup::globals_retired::firstbuf
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn last_buffer() -> *mut *mut c_void {
    crate::startup::globals_retired::lastbuf
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn buffer() -> *mut *mut c_void {
    crate::startup::globals_retired::curbuf
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn cur_buffer() -> *mut c_void {
    crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr)
}
/// The current buffer, for field reads.
#[inline(always)]
pub(crate) fn live_buffer<'a>() -> LiveBuffer<'a> {
    crate::value::window::host::curbuf_live().expect("curbuf is non-null")
}
/// The current window, for field reads.
#[inline(always)]
pub(crate) fn live_window<'a>() -> LiveWindow<'a> {
    crate::value::window::host::curwin_live().expect("curwin is non-null")
}
#[inline(always)]
pub(crate) fn window() -> *mut *mut c_void {
    crate::startup::globals_retired::curwin
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn cur_window() -> *mut c_void {
    crate::value::window::host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr)
}
#[inline(always)]
pub(crate) fn first_window() -> *mut *mut c_void {
    crate::startup::globals_retired::firstwin
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn tab() -> *mut *mut c_void {
    crate::startup::globals_retired::curtab
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn ids() -> &'static [i32] {
    &super::ex_docmd_retired::reovim_ex_range_ids
}

const EX_RANGE: u32 = 0x1;
const EX_COUNT: u32 = 0x400;
const EX_ZEROR: u32 = 0x1000;
const EX_TRLBAR_WORD: u32 = 0x8000;

/// Ex command address domain (`ADDR_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub(super) enum AddrDomain {
    Lines = 0,
    Windows = 1,
    Arguments = 2,
    Loaded = 3,
    Buffers = 4,
    Tabs = 5,
    Relative = 6,
    Valid = 7,
    Quickfix = 8,
    Unsigned = 9,
    Other = 10,
    None = 11,
}

impl AddrDomain {
    pub(super) const fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::Lines),
            1 => Some(Self::Windows),
            2 => Some(Self::Arguments),
            3 => Some(Self::Loaded),
            4 => Some(Self::Buffers),
            5 => Some(Self::Tabs),
            6 => Some(Self::Relative),
            7 => Some(Self::Valid),
            8 => Some(Self::Quickfix),
            9 => Some(Self::Unsigned),
            10 => Some(Self::Other),
            11 => Some(Self::None),
            _ => None,
        }
    }

    const fn as_raw(self) -> i32 {
        self as i32
    }
}

/// Ex range validation error kind matching `reovim_ex_range_error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum RangeError {
    InvalidRange = 0,
    NoErrors = 1,
    NoRange = 2,
    ZeroCount = 3,
    InternalInvalidDflAll = 4,
}

impl RangeError {
    const fn as_raw(self) -> i32 {
        self as i32
    }
}

pub(super) fn lines() -> i32 {
    crate::value::window::host::curbuf_live()
        .expect("curbuf is non-null")
        .line_count()
}

/// Returns the argument list length (`w_alist->al_ga.ga_len`) for `win`.
pub(super) fn win_arglist_len(win: *mut c_void) -> i32 {
    // SAFETY: Caller passes null or a valid `win_T*` whose `w_alist` points to a live `alist_T`.
    let live_win = unsafe { LiveWindow::from_raw(win) };
    live_win
        .and_then(LiveWindow::alist)
        .map_or(0, |a| a.read(alist::COUNT))
}

fn curwin_arglist_len() -> i32 {
    crate::value::window::host::curwin_live()
        .and_then(LiveWindow::alist)
        .map_or(0, |a| a.read(alist::COUNT))
}

fn current_window_number() -> i32 {
    let cur =
        crate::value::window::host::curwin_live().map_or(ptr::null(), |w| w.as_ptr().cast_const());
    reovim_cmd_current_window(cur)
}

fn window_count() -> i32 {
    crate::value::window::host::windows_live_iter().count() as i32
}

fn current_tab_number() -> i32 {
    let cur =
        crate::value::window::host::curtab_live().map_or(ptr::null(), |t| t.as_ptr().cast_const());
    reovim_cmd_current_tab(cur)
}

fn tab_count() -> i32 {
    crate::value::window::host::tabpages_live_iter().count() as i32
}

fn first_loaded_buffer<'a>() -> Option<LiveBuffer<'a>> {
    iter::successors(crate::value::window::host::firstbuf_live(), |b| b.next())
        .find(|b| b.is_loaded())
}

fn last_loaded_buffer<'a>() -> Option<LiveBuffer<'a>> {
    iter::successors(crate::value::window::host::lastbuf_live(), |b| b.prev())
        .find(|b| b.is_loaded())
}

fn curbuf_is_quickfix() -> bool {
    crate::value::window::host::curbuf_live()
        .is_some_and(|b| buffer_type_live(b, BufferTypeKind::Quickfix))
}

pub(crate) extern "C" fn reovim_cmd_current_window(win: *const c_void) -> i32 {
    let mut nr = 0;
    for w in crate::value::window::host::windows_live_iter() {
        nr += 1;
        if w.as_ptr().cast_const() == win {
            break;
        }
    }
    nr
}

pub(crate) extern "C" fn reovim_cmd_current_tab(tab: *const c_void) -> i32 {
    let mut nr = 0;
    for t in crate::value::window::host::tabpages_live_iter() {
        nr += 1;
        if t.as_ptr().cast_const() == tab {
            break;
        }
    }
    nr
}

/// Computes the target buffer number for buffer-domain Ex ranges.
pub fn reovim_cmd_buffer_count(domain: i32, line: i32, offset: i32) -> i32 {
    let loaded_only = AddrDomain::from_raw(domain) == Some(AddrDomain::Loaded);
    let mut count = offset;
    let mut b = crate::value::window::host::firstbuf_live().expect("firstbuf is non-null");
    while let Some(next_b) = b.next() {
        if b.number() >= line {
            break;
        }
        b = next_b;
    }
    fn step_buf<'a>(b: LiveBuffer<'a>, backwards: bool) -> Option<LiveBuffer<'a>> {
        if backwards { b.prev() } else { b.next() }
    }
    while count != 0 {
        count += if count < 0 { 1 } else { -1 };
        let Some(next_b) = step_buf(b, offset < 0) else {
            break;
        };
        b = next_b;
        if loaded_only {
            while !b.is_loaded() {
                let Some(next_b) = step_buf(b, offset < 0) else {
                    break;
                };
                b = next_b;
            }
        }
    }
    if loaded_only {
        while !b.is_loaded() {
            let Some(next_b) = step_buf(b, offset >= 0) else {
                break;
            };
            b = next_b;
        }
    }
    b.number()
}

fn classify_window_cmd_domain(ch: u8) -> Option<AddrDomain> {
    match ch {
        b'S' | 19 | b's' | 14 | b'n' | b'j' | 10 | b'k' | 11 | b'T' | 18 | b'r' | b'R' | b'K'
        | b'J' | b'+' | b'-' | 31 | b'_' | b'|' | b']' | 29 | b'g' | 7 | 22 | b'v' | b'h' | 8
        | b'l' | 12 | b'H' | b'L' | b'>' | b'<' | b'}' | b'f' | b'F' | 6 | b'i' | 9 | b'd' | 4 => {
            Some(AddrDomain::Other)
        }
        30 | b'^' => Some(AddrDomain::Buffers),
        17 | b'q' | 3 | b'c' | 15 | b'o' | 23 | b'w' | b'W' | b'x' | 24 => {
            Some(AddrDomain::Windows)
        }
        26 | b'z' | b'P' | b't' | 20 | b'b' | 2 | b'p' | 16 | b'=' | 13 => Some(AddrDomain::None),
        _ => None,
    }
}

/// Map a `:wincmd` subcommand byte to its Ex address domain, or `None` if unrecognized.
pub(crate) fn window_cmd_addr_domain(ch: u8) -> Option<i32> {
    classify_window_cmd_domain(ch).map(AddrDomain::as_raw)
}

/// Apply a command count to `(line1, line2, addr_count)` according to `addr_type`.
pub(crate) fn apply_cmd_count(
    addr_type: i32,
    line1: &mut i32,
    line2: &mut i32,
    addr_count: &mut i32,
    count: i32,
    validate: bool,
    max_lines: i32,
) {
    if AddrDomain::from_raw(addr_type) != Some(AddrDomain::Lines) {
        *line2 = count;
        if *addr_count == 0 {
            *addr_count = 1;
        }
    } else {
        *line1 = *line2;
        let delta = count.wrapping_sub(1);
        *line2 = if *line2 >= i32::MAX.wrapping_sub(delta) {
            i32::MAX
        } else {
            (*line2).wrapping_add(delta)
        };
        *addr_count += 1;
        if validate && *line2 > max_lines {
            *line2 = max_lines;
        }
    }
}

/// Normalize a zero range endpoint to line 1 when `EX_ZEROR` (`0x1000`) is not set.
pub(crate) fn correct_zero_range(argt: u32, line1: &mut i32, line2: &mut i32) {
    if argt & EX_ZEROR == 0 {
        if *line1 == 0 {
            *line1 = 1;
        }
        if *line2 == 0 {
            *line2 = 1;
        }
    }
}

/// Return `true` if `arg` begins with a parseable Ex count for command flags `argt`.
pub(crate) fn is_count_token_valid(argt: u32, arg: &[u8]) -> bool {
    if argt & EX_COUNT == 0 {
        return false;
    }
    let Some(&first) = arg.first() else {
        return false;
    };
    if !first.is_ascii_digit() {
        return false;
    }
    if argt & EX_TRLBAR_WORD != 0 {
        let tail = arg[1..].iter().copied().find(|b| !b.is_ascii_digit());
        if let Some(b) = tail
            && !matches!(b, b' ' | b'\t')
        {
            return false;
        }
    }
    true
}

fn should_reject_zero_count(argt: u32, count: i32) -> bool {
    count <= 0 && argt & EX_ZEROR == 0
}

fn first_nonwhite_byte(bytes: &[u8]) -> u8 {
    bytes
        .iter()
        .copied()
        .find(|b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(0)
}

fn set_address(ex: &mut Exarg, arg: Option<&[u8]>) {
    if ex.cmdidx < 0 {
        return;
    }
    ex.addr_type = if ex.cmdidx != super::lookup::count() {
        super::ex_docmd_retired::CMDNAMES.0[ex.cmdidx as usize].address
    } else {
        AddrDomain::Lines.as_raw()
    };
    if ex.cmdidx == ids()[0]
        && let Some(bytes) = arg
        && let Some(domain) = classify_window_cmd_domain(first_nonwhite_byte(bytes))
    {
        ex.addr_type = domain.as_raw();
    }
    if (ex.cmdidx == ids()[1] || ex.cmdidx == ids()[2]) && curbuf_is_quickfix() {
        ex.addr_type = AddrDomain::Other.as_raw();
    }
}

/// # Safety
/// Exarg and command table are valid; callbacks retain Native reentry semantics.
pub unsafe extern "C-unwind" fn reovim_cmd_set_address(e: *mut Exarg, p: *mut u8) {
    // SAFETY: `e` is a valid writable `Exarg`, and `p` is null or a NUL-terminated byte string.
    let (ex, arg) = unsafe {
        let arg = (!p.is_null()).then(|| {
            let white = super::arguments::leading(p, |b| matches!(b, b' ' | b'\t')).len();
            super::arguments::first_bytes(p, white + 1)
        });
        (&mut *e, arg)
    };
    set_address(ex, arg);
}

fn default_range_with_qf(addr_type: i32, qf_idx: i32) -> i32 {
    match AddrDomain::from_raw(addr_type) {
        Some(AddrDomain::Lines | AddrDomain::Other) => crate::value::window::host::curwin_live()
            .expect("curwin is non-null")
            .read(win::CURSOR)
            .line
            .min(lines()),
        Some(AddrDomain::Windows) => current_window_number(),
        Some(AddrDomain::Arguments) => (crate::value::window::host::curwin_live()
            .expect("curwin is non-null")
            .read(win::ARG_INDEX)
            + 1)
        .min(curwin_arglist_len()),
        Some(AddrDomain::Loaded | AddrDomain::Buffers) => crate::value::window::host::curbuf_live()
            .expect("curbuf is non-null")
            .number(),
        Some(AddrDomain::Tabs) => current_tab_number(),
        Some(AddrDomain::Relative | AddrDomain::Unsigned) => 1,
        Some(AddrDomain::Quickfix | AddrDomain::Valid) => qf_idx,
        Some(AddrDomain::None) | None => 0,
    }
}

/// # Safety
/// Live Native window, buffer, tab and quickfix state are valid.
pub unsafe extern "C" fn reovim_cmd_default_range(e: *mut Exarg) -> i32 {
    // SAFETY: `e` is a valid `Exarg`, and main-thread `curwin`/`curbuf`/`curtab` and quickfix state are initialized.
    let (addr_type, qf_idx) = unsafe {
        let addr_type = (*e).addr_type;
        let qf_idx = match AddrDomain::from_raw(addr_type) {
            Some(AddrDomain::Quickfix) => super::ex_docmd_retired::qf_get_cur_idx(e.cast()) as i32,
            Some(AddrDomain::Valid) => super::ex_docmd_retired::qf_get_cur_valid_idx(e.cast()),
            _ => 0,
        };
        (addr_type, qf_idx)
    };
    default_range_with_qf(addr_type, qf_idx)
}

fn all_range(ex: &mut Exarg, qf_valid_size: i32) {
    ex.line1 = 1;
    match AddrDomain::from_raw(ex.addr_type) {
        Some(AddrDomain::Lines | AddrDomain::Other) => ex.line2 = lines(),
        Some(AddrDomain::Loaded) => {
            let first = first_loaded_buffer()
                .or_else(crate::value::window::host::lastbuf_live)
                .expect("lastbuf is non-null");
            let last = last_loaded_buffer()
                .or_else(crate::value::window::host::firstbuf_live)
                .expect("firstbuf is non-null");
            ex.line1 = first.number();
            ex.line2 = last.number();
        }
        Some(AddrDomain::Buffers) => {
            ex.line1 = crate::value::window::host::firstbuf_live()
                .expect("firstbuf non-null")
                .number();
            ex.line2 = crate::value::window::host::lastbuf_live()
                .expect("lastbuf non-null")
                .number();
        }
        Some(AddrDomain::Windows) => ex.line2 = window_count(),
        Some(AddrDomain::Tabs) => ex.line2 = tab_count(),
        Some(AddrDomain::Relative) => ex.line2 = 1,
        Some(AddrDomain::Arguments) => {
            let count = curwin_arglist_len();
            if count == 0 {
                ex.line1 = 0;
                ex.line2 = 0;
            } else {
                ex.line2 = count;
            }
        }
        Some(AddrDomain::Valid) => {
            ex.line2 = if qf_valid_size == 0 { 1 } else { qf_valid_size };
        }
        Some(AddrDomain::None | AddrDomain::Unsigned | AddrDomain::Quickfix) => {
            super::ex_docmd_retired::reovim_ex_range_error(
                RangeError::InternalInvalidDflAll.as_raw(),
            );
        }
        None => {}
    }
}

/// # Safety
/// Exarg and Native address-domain storage obey the original DFLALL contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_all_range(e: *mut Exarg) {
    // SAFETY: `e` is a valid writable `Exarg`, and main-thread buffer/window/tab and quickfix state are initialized.
    let (ex, qf_valid_size) = unsafe {
        let addr_type = (*e).addr_type;
        let qf_valid_size = if AddrDomain::from_raw(addr_type) == Some(AddrDomain::Valid) {
            super::ex_docmd_retired::qf_get_valid_size(e.cast()) as i32
        } else {
            0
        };
        (&mut *e, qf_valid_size)
    };
    all_range(ex, qf_valid_size);
}

/// Applies `count` to `e` according to its address domain, optionally clamping line ranges.
pub extern "C" fn reovim_cmd_set_count(e: &mut Exarg, count: i32, validate: bool) {
    let max_lines = if validate && AddrDomain::from_raw(e.addr_type) == Some(AddrDomain::Lines) {
        lines()
    } else {
        0
    };
    apply_cmd_count(
        e.addr_type,
        &mut e.line1,
        &mut e.line2,
        &mut e.addr_count,
        count,
        validate,
        max_lines,
    );
}

/// # Safety
/// Nonempty argument arrays belong to Native allocation services; strings are borrowed.
pub unsafe extern "C" fn reovim_cmd_shift_args(e: *mut Exarg) {
    // SAFETY: `e` is a valid `Exarg` with non-null `args`/`arglens` allocated via `xcalloc` and `argc > 0`.
    unsafe {
        let ex = &mut *e;
        assert!(!ex.args.is_null() && !ex.arglens.is_null() && ex.argc > 0);
        let old_count = ex.argc;
        let oldargs = ex.args;
        let oldlengths = ex.arglens;
        let old_args_slice = slice::from_raw_parts(oldargs, old_count);
        let old_lens_slice = slice::from_raw_parts(oldlengths, old_count);

        let new_count = old_count - 1;
        ex.argc = new_count;
        if new_count > 0 {
            let new_args: *mut *mut u8 =
                reovim_xcalloc(new_count, mem::size_of::<*mut u8>()).cast();
            let new_lens: *mut usize = reovim_xcalloc(new_count, mem::size_of::<usize>()).cast();
            slice::from_raw_parts_mut(new_args, new_count).copy_from_slice(&old_args_slice[1..]);
            slice::from_raw_parts_mut(new_lens, new_count).copy_from_slice(&old_lens_slice[1..]);
            ex.args = new_args;
            ex.arglens = new_lens;
            ex.arg = old_args_slice[1];
        } else {
            ex.args = ptr::null_mut();
            ex.arglens = ptr::null_mut();
            ex.arg = old_args_slice[0].add(old_lens_slice[0]);
        }
        reovim_xfree(oldargs.cast());
        reovim_xfree(oldlengths.cast());
    }
}

/// # Safety
/// Writable exarg, Native argument arrays and optional error slot follow parser contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_parse_count(
    e: *mut Exarg,
    error: *mut *const u8,
    validate: bool,
) -> i32 {
    // SAFETY: `e` is a valid writable `Exarg` with NUL-terminated `(*e).arg`, and `error` is null or writable.
    unsafe {
        let argt = (*e).argt;
        let digits = super::arguments::leading((*e).arg, |b| b.is_ascii_digit()).len();
        let arg_bytes = super::arguments::first_bytes((*e).arg, digits + 1);
        if !is_count_token_valid(argt, arg_bytes) {
            return 1;
        }
        let n = reovim_getdigits_int32(&mut (*e).arg, false, i32::MAX);
        (*e).arg = reovim_text_skipwhite((*e).arg);
        if !(*e).args.is_null() {
            assert!((*e).argc > 0 && (*e).arg >= *(*e).args);
            let consumed = (*e).arg.offset_from(*(*e).args) as usize;
            if consumed < *(*e).arglens {
                *(*e).arglens -= consumed;
                *(*e).args = (*e).arg;
            } else {
                reovim_cmd_shift_args(e);
            }
        }
        if should_reject_zero_count(argt, n) {
            if !error.is_null() {
                *error =
                    super::ex_docmd_retired::reovim_ex_range_error(RangeError::ZeroCount.as_raw());
            }
            return 0;
        }
        reovim_cmd_set_count(&mut *e, n, validate);
        1
    }
}

/// # Safety
/// Exarg is writable and has Native range flags.
pub unsafe extern "C" fn reovim_cmd_correct_range(e: *mut Exarg) {
    // SAFETY: `e` is a valid writable `Exarg`.
    let ex = unsafe { &mut *e };
    correct_zero_range(ex.argt, &mut ex.line1, &mut ex.line2);
}

fn check_invalid_range(ex: &Exarg, qf_valid_size: usize) -> Option<RangeError> {
    if ex.line1 < 0 || ex.line2 < 0 || ex.line1 > ex.line2 {
        return Some(RangeError::InvalidRange);
    }
    if ex.argt & EX_RANGE == 0 {
        return None;
    }
    match AddrDomain::from_raw(ex.addr_type) {
        Some(AddrDomain::Lines) => {
            let extra = i32::from(ex.cmdidx == ids()[3] || ex.cmdidx == ids()[4]);
            (ex.line2 > lines().wrapping_add(extra)).then_some(RangeError::InvalidRange)
        }
        Some(AddrDomain::Arguments) => {
            let count = curwin_arglist_len();
            (ex.line2 > count + i32::from(count == 0)).then_some(RangeError::InvalidRange)
        }
        Some(AddrDomain::Buffers) => (ex.line1 < 1
            || ex.line2 > super::ex_docmd_retired::get_highest_fnum())
        .then_some(RangeError::InvalidRange),
        Some(AddrDomain::Loaded) => {
            let (Some(first), Some(last)) = (first_loaded_buffer(), last_loaded_buffer()) else {
                return Some(RangeError::InvalidRange);
            };
            (ex.line1 < first.number() || ex.line2 > last.number())
                .then_some(RangeError::InvalidRange)
        }
        Some(AddrDomain::Windows) => {
            (ex.line2 > window_count()).then_some(RangeError::InvalidRange)
        }
        Some(AddrDomain::Tabs) => (ex.line2 > tab_count()).then_some(RangeError::InvalidRange),
        Some(AddrDomain::Quickfix) => (ex.line2 <= 0).then_some(if ex.addr_count == 0 {
            RangeError::NoErrors
        } else {
            RangeError::InvalidRange
        }),
        Some(AddrDomain::Valid) => ((ex.line2 != 1 && ex.line2 as usize > qf_valid_size)
            || ex.line2 < 0)
            .then_some(RangeError::InvalidRange),
        _ => None,
    }
}

/// # Safety
/// Exarg and Native address-domain globals/callbacks retain original lifetime contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_invalid_range(e: *mut Exarg) -> *mut u8 {
    // SAFETY: `e` is a valid `Exarg`, and main-thread buffer/window/tab and quickfix state are initialized.
    let (ex, qf_valid_size) = unsafe {
        let qf_valid_size = if (*e).line1 >= 0
            && (*e).line2 >= 0
            && (*e).line1 <= (*e).line2
            && (*e).argt & EX_RANGE != 0
            && AddrDomain::from_raw((*e).addr_type) == Some(AddrDomain::Valid)
            && (*e).line2 != 1
        {
            super::ex_docmd_retired::qf_get_valid_size(e.cast())
        } else {
            0
        };
        (&*e, qf_valid_size)
    };
    match check_invalid_range(ex, qf_valid_size) {
        Some(err) => super::ex_docmd_retired::reovim_ex_range_error(err.as_raw()),
        None => ptr::null_mut(),
    }
}

/// Returns the translated address error message for the given range domain.
pub extern "C-unwind" fn reovim_cmd_addr_error(domain: i32) -> *const u8 {
    let err = if AddrDomain::from_raw(domain) == Some(AddrDomain::None) {
        RangeError::NoRange
    } else {
        RangeError::InvalidRange
    };
    super::ex_docmd_retired::reovim_ex_range_error(err.as_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addr_domain_round_trips_valid_codes_and_rejects_unknown() {
        for raw in 0..=11 {
            let domain = AddrDomain::from_raw(raw).expect("valid domain code");
            assert_eq!(domain.as_raw(), raw);
        }
        assert_eq!(AddrDomain::from_raw(-1), None);
        assert_eq!(AddrDomain::from_raw(12), None);
    }

    #[test]
    fn window_cmd_addr_domain_classifies_commands() {
        assert_eq!(
            window_cmd_addr_domain(b'j'),
            Some(AddrDomain::Other.as_raw())
        );
        assert_eq!(
            window_cmd_addr_domain(b'^'),
            Some(AddrDomain::Buffers.as_raw())
        );
        assert_eq!(
            window_cmd_addr_domain(b'q'),
            Some(AddrDomain::Windows.as_raw())
        );
        assert_eq!(
            window_cmd_addr_domain(b'='),
            Some(AddrDomain::None.as_raw())
        );
        assert_eq!(window_cmd_addr_domain(b'?'), None);
    }

    #[test]
    fn apply_cmd_count_handles_lines_non_lines_clamp_and_saturation() {
        let (mut l1, mut l2, mut cnt) = (1, 10, 0);
        apply_cmd_count(
            AddrDomain::Lines.as_raw(),
            &mut l1,
            &mut l2,
            &mut cnt,
            5,
            true,
            12,
        );
        assert_eq!((l1, l2, cnt), (10, 12, 1));

        let (mut l1, mut l2, mut cnt) = (1, i32::MAX - 2, 1);
        apply_cmd_count(
            AddrDomain::Lines.as_raw(),
            &mut l1,
            &mut l2,
            &mut cnt,
            10,
            false,
            0,
        );
        assert_eq!((l1, l2, cnt), (i32::MAX - 2, i32::MAX, 2));

        let (mut l1, mut l2, mut cnt) = (1, 3, 0);
        apply_cmd_count(
            AddrDomain::Windows.as_raw(),
            &mut l1,
            &mut l2,
            &mut cnt,
            4,
            true,
            10,
        );
        assert_eq!((l1, l2, cnt), (1, 4, 1));
    }

    #[test]
    fn correct_zero_range_respects_zero_flag() {
        let (mut l1, mut l2) = (0, 0);
        correct_zero_range(0, &mut l1, &mut l2);
        assert_eq!((l1, l2), (1, 1));

        let (mut l1, mut l2) = (0, 0);
        correct_zero_range(EX_ZEROR, &mut l1, &mut l2);
        assert_eq!((l1, l2), (0, 0));
    }

    #[test]
    fn is_count_token_valid_checks_flags_and_word_boundary() {
        assert!(!is_count_token_valid(0, b"12"));
        assert!(!is_count_token_valid(EX_COUNT, b""));
        assert!(!is_count_token_valid(EX_COUNT, b"abc"));
        assert!(is_count_token_valid(EX_COUNT, b"12abc"));
        assert!(!is_count_token_valid(EX_COUNT | EX_TRLBAR_WORD, b"12abc"));
        assert!(is_count_token_valid(EX_COUNT | EX_TRLBAR_WORD, b"12 foo"));
        assert!(is_count_token_valid(EX_COUNT | EX_TRLBAR_WORD, b"12\tbar"));
        assert!(is_count_token_valid(EX_COUNT | EX_TRLBAR_WORD, b"12"));
    }

    #[test]
    fn zero_count_rejection_and_first_nonwhite_byte_work() {
        assert!(should_reject_zero_count(0, 0));
        assert!(should_reject_zero_count(0, -3));
        assert!(!should_reject_zero_count(EX_ZEROR, 0));
        assert!(!should_reject_zero_count(0, 1));

        assert_eq!(first_nonwhite_byte(b"  \t q"), b'q');
        assert_eq!(first_nonwhite_byte(b"   \t"), 0);
        assert_eq!(first_nonwhite_byte(b""), 0);
    }
}
