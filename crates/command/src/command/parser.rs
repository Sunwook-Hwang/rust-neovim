//! Command parsing composes Rust byte kernels while borrowing Native search and mark state.
use super::ex_docmd_retired::parser_native as native;
use super::{
    arguments::{
        checkforcmd_match, reovim_cmd_check_nextcmd, reovim_cmd_has_expr_args,
        reovim_cmd_parse_register, should_parse_bang, skipwhite_offset,
    },
    dispatch::{NativeModifiers, reovim_undo_cmdmod},
    filename::{reovim_append_command, reovim_separate_nextcmd},
    lookup::reovim_cmd_after_range,
    operations::cursor,
    ranges::{
        AddrDomain, Exarg, current_tab_nr, current_tab_number, current_window_number,
        curwin_arglist_len, last_loaded_buffer, lines, reovim_cmd_addr_error,
        reovim_cmd_address_domain, reovim_cmd_all_range, reovim_cmd_buffer_count,
        reovim_cmd_default_range, reovim_cmd_parse_count, tab_count, window_count,
    },
    substitution::{find_vimgrep_pattern, skip_pattern},
};
use crate::{
    allocation::reovim_xmemdupz,
    garray::string_len,
    regex::{Match, Prog},
    text::reovim_text_skipwhite,
    value::{ex_command::AddressRequest, mbyte::Position, window::host},
};
use core::{ffi::CStr, mem::MaybeUninit, ptr};
use reovim_base::{
    errors::E_INVRANGE, ex_scan::skip_ex_range, line_source::SourceKind, window_cursor,
};
use reovim_features::ex_command::ExCommand;
use reovim_state::typed_refs::win;
/// Whether `e` was typed at the `:` prompt of Ex mode.
#[cold]
fn reads_from_ex_prompt(e: &Exarg) -> bool {
    e.source
        .get()
        .is_some_and(|source| source.kind() == SourceKind::ExPrompt)
}
#[repr(C)]
pub struct ParseInfo {
    pub modifiers: NativeModifiers,
    pub file: bool,
    pub bar: bool,
}
const E_LINE_NUMBER_OUT_OF_RANGE: &CStr = c"E1247: Line number out of range";
/// The command that an empty line in Ex mode runs; only its place tells it from a typed `+`.
pub(super) static EXMODE_PLUS: &CStr = c"+";
fn parser_error_text(kind: i32) -> *const u8 {
    match kind {
        1 => c"E464: Ambiguous use of user-defined command"
            .as_ptr()
            .cast(),
        2 => c"E492: Not an editor command".as_ptr().cast(),
        3 => c"E477: No ! allowed".as_ptr().cast(),
        _ => c"E481: No range allowed".as_ptr().cast(),
    }
}
fn id(i: usize) -> i32 {
    native::id(i)
}
/// Whether `c` ends a command, so that a modifier has nothing to modify.
fn ends_command(c: u8) -> bool {
    matches!(c, 0 | b'|' | b'"' | b'\n')
}
/// Returns whether command `e` should be skipped while inside a false conditional branch.
pub fn reovim_skip_command(e: &Exarg) -> bool {
    e.skip != 0
        && (e.cmdidx < 0
            || e.cmdidx as usize >= native::SKIP_COUNT
            || native::skip_flag(e.cmdidx as usize) == 0)
}
/// The modifiers in front of a command.
#[derive(Default)]
pub(super) struct Modifiers {
    flags: i32,
    split: i32,
    tab: i32,
    verbose: i32,
    filter_force: bool,
    /// The allocated pattern of `:filter` and its program, which is null for a wrong pattern.
    filter: Option<(*mut u8, *mut Prog)>,
}

impl Modifiers {
    /// Puts them into `running`, which has none yet.
    pub(super) fn store(self, running: &mut NativeModifiers) {
        running.flags = self.flags;
        running.split = self.split;
        running.tab = self.tab;
        running.verbose = self.verbose;
        running.filter_force = self.filter_force;
        if let Some((pattern, prog)) = self.filter {
            running.filter_pattern = pattern;
            running.filter_match = MaybeUninit::new(Match::for_prog(prog, false));
        }
    }
}

/// What stands after the modifiers of a command line.
enum AfterModifiers {
    Command,
    /// An empty line typed in Ex mode, which means `:+`.
    Plus,
    Nothing,
    /// No command here; the next one is at this place.
    Next(Option<usize>),
    /// The range of a `:tab` is wrong.
    BadTab(Option<&'static CStr>),
}

/// Reads the modifiers in front of the command (nvim's `parse_command_modifiers()`) and moves the
/// command line past them. `Ok(false)` when no command follows. `mods` stays `None` for a line that
/// starts with its command.
#[inline]
pub(super) fn reovim_parse_modifiers(
    e: &mut ExCommand<'_>,
    mods: &mut Option<Modifiers>,
    skip_only: bool,
) -> Result<bool, Option<&'static CStr>> {
    let bytes = e.cmd();
    let blanks = skipwhite_offset(bytes);
    if is_no_modifier(&bytes[blanks..]) {
        if blanks != 0 {
            e.advance_cmd(blanks, None);
        }
        return Ok(true);
    }
    parse_some_modifiers(e, mods.insert(Modifiers::default()), skip_only)
}

/// Whether `text` starts with a command name that is no modifier, as most lines do. The other
/// answer only means that it takes a closer look.
#[inline(always)]
const fn is_no_modifier(text: &[u8]) -> bool {
    match text {
        [b'b' | b't', b'o', ..]
        | [b'a', b'b', b'o', ..]
        | [b'b', b'e', b'l', ..]
        | [b'b', b'r', b'o', ..]
        | [b'c', b'o', b'n', ..]
        | [b'f', b'i', b'l', ..]
        | [b'h', b'i', b'd', ..]
        | [b'h', b'o', b'r', ..]
        | [b'k', b'e', b'e', ..]
        | [b'l', b'e', b'f', ..]
        | [b'l', b'o', b'c', ..]
        | [b'n', b'o', b'a' | b's', ..]
        | [b'r', b'i', b'g', ..]
        | [b's', b'a', b'n', ..]
        | [b's', b'i', b'l', ..]
        | [b't', b'a', b'b', ..]
        | [b'u', b'n', b's', ..]
        | [b'v', b'e', b'r', ..] => false,
        [first, ..] => first.is_ascii_alphabetic(),
        [] => false,
    }
}
const _: () = {
    let mut i = 0;
    while i < MODIFIERS.len() {
        assert!(!is_no_modifier(MODIFIERS[i].0));
        i += 1;
    }
};

#[inline(never)]
fn parse_some_modifiers(
    e: &mut ExCommand<'_>,
    mods: &mut Modifiers,
    skip_only: bool,
) -> Result<bool, Option<&'static CStr>> {
    const VISUAL: &[u8] = b"'<,'>";
    let text = e.cmd_cstr();
    let bytes = text.to_bytes();
    let visual = bytes
        .strip_prefix(VISUAL)
        .is_some_and(|rest| !matches!(rest.get(skipwhite_offset(rest)), None | Some(b'|')));
    let start = if visual { VISUAL.len() } else { 0 };
    let mut at = start;
    // The patterns of `:filter` end in a NUL from here on: the first and the last one.
    let mut ends = None;
    let after = scan_modifiers(e, text, &mut at, &mut ends, mods, skip_only);
    if !skip_only && matches!(after, AfterModifiers::Plus | AfterModifiers::Nothing) {
        super::ex_docmd_retired::set_ex_pressedreturn(true);
    }
    match after {
        AfterModifiers::Command if visual && at == start => at = 0,
        AfterModifiers::Command if visual => {
            // The range goes behind the modifiers, with a colon over the blank between them.
            let colon = at - 1;
            let mut moved = bytes[start..colon].to_vec();
            moved.push(b':');
            moved.extend_from_slice(VISUAL);
            e.overwrite_cmd(&moved);
            at -= start;
            // A pattern that ended in that blank has no end now, as in nvim.
            ends = match ends {
                Some((first, _)) if first == colon => None,
                Some((first, last)) if last == colon => Some((first - start, first - start)),
                ends => ends.map(|(first, last)| (first - start, last - start)),
            };
        }
        AfterModifiers::Next(next) => e.set_next_in_cmd(next),
        _ => {}
    }
    e.advance_cmd(at, ends);
    match after {
        AfterModifiers::Command => Ok(true),
        AfterModifiers::Plus => {
            e.set_cmd_constant(if visual { c"'<,'>+" } else { EXMODE_PLUS });
            Ok(true)
        }
        AfterModifiers::Nothing | AfterModifiers::Next(_) => Ok(false),
        AfterModifiers::BadTab(error) => Err(error),
    }
}

/// Moves the command line past the modifiers without a use of them.
pub(crate) fn skip_modifiers(e: &mut ExCommand<'_>) {
    // Whether a command follows is up to the caller, who looks at the text.
    let _ = reovim_parse_modifiers(e, &mut None, true);
}

/// Moves `at` along `text`, the command line of `e`, past the modifiers.
fn scan_modifiers(
    e: &ExCommand<'_>,
    text: &CStr,
    at: &mut usize,
    ends: &mut Option<(usize, usize)>,
    mods: &mut Modifiers,
    skip_only: bool,
) -> AfterModifiers {
    let bytes = text.to_bytes();
    let byte = |at: usize| bytes.get(at).copied().unwrap_or(0);
    'modifier: loop {
        while matches!(byte(*at), b' ' | b'\t' | b':') {
            *at += 1;
        }
        if is_no_modifier(&bytes[*at..]) {
            return AfterModifiers::Command;
        }
        match byte(*at) {
            b'"' => {
                let rest = &bytes[*at..];
                let end = rest.iter().position(|&b| b == b'\n');
                return AfterModifiers::Next(end.map(|end| *at + end + 1));
            }
            b'\n' => return AfterModifiers::Next(Some(*at + 1)),
            0 => {
                let plus = reovim_base::editor_globals::exmode_active()
                    && reads_from_ex_prompt(e)
                    && has_next_line();
                return if plus {
                    AfterModifiers::Plus
                } else {
                    AfterModifiers::Nothing
                };
            }
            _ => {}
        }
        let after = |from: usize, name: &[u8], min: i32| {
            after_command_name(&bytes[from..], name, min).map(|len| from + len)
        };
        // Most commands have no range, and no range starts with a letter.
        let name_at = if byte(*at).is_ascii_alphabetic() {
            *at
        } else {
            *at + skip_ex_range(&bytes[*at..]).0
        };
        // Ordered rules preserve abbreviation precedence without allocating.
        for (name, min, split, index) in modifiers_starting_with(byte(name_at)) {
            if let Some(next) = after(*at, name, *min) {
                if *split {
                    mods.split |= id(*index);
                } else {
                    mods.flags |= id(*index);
                }
                *at = next;
                continue 'modifier;
            }
        }
        match byte(name_at) {
            b'f' => {
                let Some(mut from) = after(name_at, b"filter", 4) else {
                    return AfterModifiers::Command;
                };
                if byte(from) == b'!' {
                    mods.filter_force = true;
                    from += 1;
                    from += skipwhite_offset(&bytes[from..]);
                }
                if ends_command(byte(from)) {
                    return AfterModifiers::Command;
                }
                let Some(pattern) = find_vimgrep_pattern(&text[from..], !skip_only) else {
                    return AfterModifiers::Command;
                };
                if !skip_only && from + pattern.end < bytes.len() {
                    let end = from + pattern.end;
                    *ends = Some((ends.map_or(end, |(first, _)| first), end));
                }
                if from + pattern.next >= bytes.len() {
                    return AfterModifiers::Command;
                }
                if !skip_only {
                    let pattern = &bytes[from + pattern.start..from + pattern.end];
                    let filter = compile_filter(pattern);
                    mods.filter = Some(filter);
                    if filter.1.is_null() {
                        return AfterModifiers::Command;
                    }
                }
                *at = from + pattern.next;
            }
            b'h' => match after(name_at, b"hide", 3) {
                Some(next) if name_at == *at && !ends_command(byte(next)) => {
                    *at = next;
                    mods.flags |= id(10);
                }
                _ => return AfterModifiers::Command,
            },
            b's' => {
                let Some(next) = after(*at, b"silent", 3) else {
                    return AfterModifiers::Command;
                };
                *at = next;
                mods.flags |= id(15);
                if byte(next) == b'!' && !matches!(bytes[next - 1], b' ' | b'\t') {
                    *at = next + 1 + skipwhite_offset(&bytes[next + 1..]);
                    mods.flags |= id(16);
                }
            }
            b't' => {
                let Some(next) = after(name_at, b"tab", 3) else {
                    return AfterModifiers::Command;
                };
                if !skip_only {
                    let tabs = AddressRequest {
                        command: Some(e.cmdidx),
                        domain: AddrDomain::Tabs as i32,
                        skip: e.skip != 0,
                        silent: false,
                        to_other_file: false,
                        count: 1,
                    };
                    let (nr, len) = match reovim_get_address(&text[*at..], &tabs) {
                        Ok(address) => address,
                        Err(error) => return AfterModifiers::BadTab(error),
                    };
                    let Some(tab) = tab_after(nr) else {
                        *at += len;
                        return AfterModifiers::BadTab(Some(E_INVRANGE));
                    };
                    mods.tab = tab;
                }
                *at = next;
            }
            b'v' => {
                let Some(next) = after(name_at, b"verbose", 4) else {
                    return AfterModifiers::Command;
                };
                mods.verbose = if byte(*at).is_ascii_digit() {
                    reovim_base::text::atoi(&bytes[*at..]).wrapping_add(1)
                } else {
                    2
                };
                *at = next;
            }
            _ => return AfterModifiers::Command,
        }
    }
}

/// The length of the command name at the start of `text`, `name` or an abbreviation of at least
/// `min` letters, with the blanks after it.
fn after_command_name(text: &[u8], name: &[u8], min: i32) -> Option<usize> {
    // Most commands differ at the second letter: do not look at the rest of those.
    if min > 1 && !text.is_empty() && text.get(1) != name.get(1) {
        return None;
    }
    let len = checkforcmd_match(text, name, min)?;
    Some(len + skipwhite_offset(&text[len..]))
}

/// The allocated pattern of `:filter` and its program.
#[cold]
fn compile_filter(pattern: &[u8]) -> (*mut u8, *mut Prog) {
    // SAFETY: `pattern` is readable for its length, and the copy ends in a NUL.
    unsafe {
        let copy = reovim_xmemdupz(pattern.as_ptr().cast(), pattern.len()).cast::<u8>();
        (copy, super::ex_docmd_retired::vim_regcomp(copy, id(20)))
    }
}

/// A command modifier: its name, the shortest abbreviation, whether it sets a split flag, and which.
type ModifierName = (&'static [u8], i32, bool, usize);
/// Those with the same first letter are together, the one an abbreviation means first.
const MODIFIERS: &[ModifierName] = &[
    (b"aboveleft", 3, true, 0),
    (b"belowright", 3, true, 1),
    (b"browse", 3, false, 2),
    (b"botright", 2, true, 3),
    (b"confirm", 4, false, 4),
    (b"horizontal", 3, true, 9),
    (b"keepmarks", 3, false, 5),
    (b"keepalt", 5, false, 6),
    (b"keeppatterns", 5, false, 7),
    (b"keepjumps", 5, false, 8),
    (b"lockmarks", 3, false, 11),
    (b"leftabove", 5, true, 0),
    (b"noautocmd", 3, false, 12),
    (b"noswapfile", 3, false, 13),
    (b"rightbelow", 6, true, 1),
    (b"sandbox", 3, false, 14),
    (b"topleft", 2, true, 19),
    (b"unsilent", 3, false, 17),
    (b"vertical", 4, true, 18),
];
/// Where the names with each first letter begin and end in `MODIFIERS`. Every command that runs is
/// looked up here, and most are no modifier.
const MODIFIERS_BY_INITIAL: [(u8, u8); 26] = {
    let mut ranges = [(0, 0); 26];
    let mut i = 0;
    while i < MODIFIERS.len() {
        let letter = (MODIFIERS[i].0[0] - b'a') as usize;
        if ranges[letter].1 == 0 {
            ranges[letter].0 = i as u8;
        }
        assert!(i == 0 || MODIFIERS[i - 1].0[0] <= MODIFIERS[i].0[0]);
        i += 1;
        ranges[letter].1 = i as u8;
    }
    ranges
};
fn modifiers_starting_with(first: u8) -> &'static [ModifierName] {
    match MODIFIERS_BY_INITIAL.get(usize::from(first.wrapping_sub(b'a'))) {
        Some(&(start, end)) => &MODIFIERS[usize::from(start)..usize::from(end)],
        None => &[],
    }
}
/// Whether the cursor is above the last line: an empty line typed in Ex mode goes to the next one.
#[cold]
#[inline(never)]
fn has_next_line() -> bool {
    crate::value::window::host::curwin_live()
        .is_some_and(|window| window.read(win::CURSOR).line < lines())
}
/// The tab page `:tab` puts a window after, `nr` or, for `i32::MAX`, the current one.
#[cold]
#[inline(never)]
fn tab_after(nr: i32) -> Option<i32> {
    if nr == i32::MAX {
        return Some(current_tab_nr(reovim_base::live_state::current_tab()) + 1);
    }
    (0..=current_tab_nr(None)).contains(&nr).then(|| nr + 1)
}
/// The lines a command is for, while its addresses are read.
struct AddressRange {
    line1: i32,
    line2: i32,
    count: i32,
    /// An address before a `;` moved the cursor.
    cursor_moved: bool,
}

/// Reads the addresses in front of the command (nvim's `parse_cmd_address()`) and moves the command
/// line past them, as far as they are right.
pub(crate) fn reovim_parse_address(
    e: &mut ExCommand<'_>,
    silent: bool,
) -> Result<(), Option<&'static CStr>> {
    let text = e.cmd_cstr();
    let mut at = skipwhite_offset(text.to_bytes());
    if e.addr_count == 0 && text.to_bytes().get(at).is_some_and(u8::is_ascii_alphabetic) {
        // No address starts with a letter: the range is the default one.
        let line = reovim_cmd_default_range(e);
        if at != 0 {
            e.advance_cmd(at, None);
        }
        e.set_line2(line);
        e.set_line1(line);
        return Ok(());
    }
    let mut range = AddressRange {
        line1: e.line1,
        line2: e.line2,
        count: e.addr_count,
        cursor_moved: false,
    };
    let result = parse_addresses(e, text, &mut at, &mut range, silent);
    if at != 0 {
        e.advance_cmd(at, None);
    }
    e.set_line1(range.line1);
    e.set_line2(range.line2);
    e.set_addr_count(range.count);
    if range.cursor_moved {
        native::check_cursor(super::ranges::live_window());
    }
    result
}

fn parse_addresses(
    e: &ExCommand<'_>,
    text: &CStr,
    at: &mut usize,
    range: &mut AddressRange,
    silent: bool,
) -> Result<(), Option<&'static CStr>> {
    let bytes = text.to_bytes();
    let addr = AddrDomain::from_raw(e.addr_type);
    let mut request = AddressRequest {
        command: Some(e.cmdidx),
        domain: e.addr_type,
        skip: e.skip != 0,
        silent,
        to_other_file: false,
        count: 0,
    };
    let mut number;
    loop {
        range.line1 = range.line2;
        range.line2 = reovim_cmd_default_range(e);
        request.to_other_file = range.count == 0;
        request.count += 1;
        let len;
        (number, len) = reovim_get_address(&text[*at..], &request)?;
        *at += len;
        let next = bytes.get(*at);
        if number != i32::MAX {
            range.line2 = number;
        } else if next == Some(&b'%') {
            *at += 1;
            if let Some((first, last)) = whole_range(e.cmdidx, addr)? {
                (range.line1, range.line2) = (first, last);
            }
            range.count += 1;
        } else if next == Some(&b'*') {
            if addr != Some(AddrDomain::Lines) {
                return Err(Some(E_INVRANGE));
            }
            *at += 1;
            if !request.skip {
                let buffer = super::ranges::live_buffer().raw();
                let line = |name| {
                    marked_line(super::ex_docmd_retired::mark_get_visual(
                        buffer,
                        i32::from(name),
                    ))
                };
                (range.line1, range.line2) = (line(b'<')?, line(b'>')?);
                range.count += 1;
            }
        }
        range.count += 1;
        match bytes.get(*at) {
            Some(b';') => {
                if !request.skip {
                    window_cursor::set_cursor_line(range.line2);
                    if range.line2 > 0 {
                        native::check_cursor(super::ranges::live_window());
                    } else {
                        host::check_cursor_col(super::ranges::live_window());
                    }
                    range.cursor_moved = true;
                }
            }
            Some(b',') => {}
            _ => break,
        }
        *at += 1;
    }
    if range.count == 1 {
        range.line1 = range.line2;
        if number == i32::MAX {
            range.count = 0;
        }
    }
    Ok(())
}

/// What `%` means in `domain`; `None` where it leaves the range as it is.
fn whole_range(
    cmdidx: i32,
    domain: Option<AddrDomain>,
) -> Result<Option<(i32, i32)>, Option<&'static CStr>> {
    let last = || last_address(Some(cmdidx), domain);
    Ok(Some(match domain {
        Some(AddrDomain::Lines | AddrDomain::Other) => (1, lines()),
        Some(AddrDomain::Loaded | AddrDomain::Buffers) => {
            let mut first = host::firstbuf_live().expect("firstbuf is non-null");
            while domain == Some(AddrDomain::Loaded) && !first.is_loaded() {
                let Some(next) = first.next() else { break };
                first = next;
            }
            (first.number(), last().unwrap_or_default())
        }
        // No builtin command takes '%' with window/tab addresses.
        Some(AddrDomain::Windows | AddrDomain::Tabs) if cmdidx >= 0 => {
            return Err(Some(E_INVRANGE));
        }
        Some(AddrDomain::Windows | AddrDomain::Tabs) => (1, last().unwrap_or_default()),
        Some(AddrDomain::Relative | AddrDomain::Unsigned | AddrDomain::Quickfix) => {
            return Err(Some(E_INVRANGE));
        }
        Some(AddrDomain::Arguments) => {
            let len = curwin_arglist_len();
            (i32::from(len != 0), len)
        }
        Some(AddrDomain::Valid) => (1, last().unwrap_or(1)),
        // ADDR_NONE gives its error later if a range was found.
        Some(AddrDomain::None) | None => return Ok(None),
    }))
}
/// # Safety
/// Writable command storage, output structs and host globals obey the Native parse_cmdline contract.
pub unsafe extern "C-unwind" fn reovim_parse_cmdline(
    cmdline: *mut *mut u8,
    e: *mut Exarg,
    info: *mut ParseInfo,
    error: *mut *const u8,
) -> bool {
    // SAFETY: Caller passes valid `cmdline`, `e`, `info`, and `error` pointers on the editor thread.
    unsafe {
        let saved_return = super::ex_docmd_retired::ex_pressedreturn();
        let saved_cursor = *cursor();
        super::ex_docmd_retired::save_last_search_pattern();
        ptr::write_bytes(info, 0, 1);
        ptr::write_bytes(e, 0, 1);
        (*e).line1 = 1;
        (*e).line2 = 1;
        (*e).cmd = *cmdline;
        (*e).cmdlinep = cmdline;
        let original = (*e).cmd;
        let result = 'parse: {
            let mut mods = None;
            let parsed = reovim_parse_modifiers(&mut ExCommand::new(&mut *e), &mut mods, false);
            if let Some(mods) = mods {
                mods.store(&mut (*info).modifiers);
            }
            if let Err(Some(text)) = parsed {
                *error = text.as_ptr().cast();
            }
            let after = (*e).cmd;
            if parsed != Ok(true) && after == original {
                break 'parse false;
            }
            let Some(after_name) = reovim_cmd_after_range(&mut ExCommand::new(&mut *e)) else {
                *error = parser_error_text(1);
                break 'parse false;
            };
            let mut p = after.add(after_name);
            let after_name = || Some(&(*e).command_text().to_bytes()[after_name..]);
            if let Some(domain) = reovim_cmd_address_domain((*e).cmdidx, after_name) {
                (*e).addr_type = domain;
            }
            if let Err(text) = reovim_parse_address(&mut ExCommand::new(&mut *e), true) {
                if let Some(text) = text {
                    *error = text.as_ptr().cast();
                }
                break 'parse false;
            }
            (*e).cmd = super::colon_white((*e).cmd, true);
            if *(*e).cmd == b'"' || (*(*e).cmd == 0 && (*e).addr_count == 0 && after == *cmdline) {
                break 'parse false;
            }
            if *(*e).cmd == 0 && (*e).cmdidx == id(21) {
                (*e).arg = (*e).cmd;
                if (*e).addr_count > 0 {
                    (*e).argt = id(22) as u32;
                } else {
                    (*e).argt = 0;
                    (*e).addr_type = 11;
                }
                break 'parse true;
            }
            if (*e).cmdidx == id(21) {
                let message = parser_error_text(2);
                let len = string_len(message)
                    .min(crate::command::ex_docmd_retired::filename_native::IO_SIZE - 1);
                ptr::copy_nonoverlapping(
                    message,
                    crate::command::ex_docmd_retired::filename_native::io(),
                    len,
                );
                *crate::command::ex_docmd_retired::filename_native::io().add(len) = 0;
                reovim_append_command(if after.is_null() { *cmdline } else { after });
                *error = crate::command::ex_docmd_retired::filename_native::io();
                break 'parse false;
            }
            let bang = should_parse_bang((*e).cmdidx, *p);
            (*e).forceit = i32::from(bang);
            if bang {
                p = p.add(1);
            }
            if (*e).cmdidx >= 0 {
                (*e).argt = super::lookup::commands()[(*e).cmdidx as usize].flags;
            }
            (*e).arg = if (*e).cmdidx == id(23) {
                p
            } else {
                reovim_text_skipwhite(p)
            };
            if (*e).cmdidx == id(24) && (*e).forceit != 0 {
                (*e).forceit = 0;
            }
            if (*e).argt & id(25) as u32 != 0 {
                reovim_separate_nextcmd(&mut ExCommand::new(&mut *e));
            } else if reovim_cmd_has_expr_args((*e).cmdidx) {
                let mut p = (*e).arg;
                while !matches!(*p, 0 | b'|' | b'\n') {
                    let before = p;
                    reovim_base::editor_globals::add_emsg_skip(1);
                    super::ex_docmd_retired::skip_expr((&raw mut p).cast(), ptr::null_mut());
                    reovim_base::editor_globals::add_emsg_skip(-1);
                    if p == before {
                        p = p.add(1);
                    }
                }
                if matches!(*p, b'|' | b'\n') {
                    (*e).nextcmd = reovim_cmd_check_nextcmd(p);
                    *p = 0;
                }
            }
            if (*e).argt & id(26) as u32 == 0 && (*e).forceit != 0 {
                *error = parser_error_text(3);
                break 'parse false;
            }
            if (*e).argt & id(22) as u32 == 0 && (*e).addr_count > 0 {
                *error = parser_error_text(4);
                break 'parse false;
            }
            if (*e).argt & id(27) as u32 != 0 && (*e).addr_count == 0 {
                reovim_cmd_all_range(&mut *e);
            }
            reovim_cmd_parse_register(&mut ExCommand::new(&mut *e));
            if let Err(text) = reovim_cmd_parse_count(&mut ExCommand::new(&mut *e), false) {
                *error = text;
                break 'parse false;
            }
            if !(*e).nextcmd.is_null() {
                (*e).nextcmd = super::colon_white((*e).nextcmd, true);
            }
            (*info).file = (*e).argt & id(28) as u32 != 0;
            (*info).bar = (*e).argt & id(25) as u32 != 0;
            true
        };
        if !result {
            reovim_undo_cmdmod(&raw mut (*info).modifiers);
        }
        super::ex_docmd_retired::set_ex_pressedreturn(saved_return);
        *cursor() = saved_cursor;
        super::ex_docmd_retired::restore_last_search_pattern();
        result
    }
}

/// Value of `.`, and the base of a bare `+N`/`-N`, in `domain` (nvim's `get_address()`). Only the
/// quickfix domains need the command, and an address outside a command never has them.
fn current_address(cmdidx: Option<i32>, domain: Option<AddrDomain>) -> i32 {
    let window = super::ranges::live_window();
    match domain {
        Some(AddrDomain::Lines | AddrDomain::Other) => window.read(win::CURSOR).line,
        Some(AddrDomain::Windows) => current_window_number(),
        Some(AddrDomain::Arguments) => window.read(win::ARG_INDEX) + 1,
        Some(AddrDomain::Loaded | AddrDomain::Buffers) => super::ranges::live_buffer().number(),
        Some(AddrDomain::Tabs) => current_tab_number(),
        Some(AddrDomain::Quickfix) => {
            cmdidx.map_or(0, |cmd| super::ex_docmd_retired::qf_get_cur_idx(cmd) as i32)
        }
        Some(AddrDomain::Valid) => {
            cmdidx.map_or(0, |cmd| super::ex_docmd_retired::qf_get_cur_valid_idx(cmd))
        }
        Some(AddrDomain::Relative) => 1,
        Some(AddrDomain::Unsigned | AddrDomain::None) | None => 0,
    }
}

/// Value of `$` in `domain` (nvim's `get_address()`); `None` where `$` is not an address.
fn last_address(cmdidx: Option<i32>, domain: Option<AddrDomain>) -> Option<i32> {
    Some(match domain? {
        AddrDomain::Lines | AddrDomain::Other => lines(),
        AddrDomain::Windows => window_count(),
        AddrDomain::Arguments => curwin_arglist_len(),
        AddrDomain::Loaded => last_loaded_buffer().or_else(host::firstbuf_live)?.number(),
        AddrDomain::Buffers => host::lastbuf_live()?.number(),
        AddrDomain::Tabs => tab_count(),
        // Every entry counts for ADDR_QUICKFIX; only valid entries (or, for
        // :cfdo/:lfdo, files) for ADDR_QUICKFIX_VALID.
        AddrDomain::Quickfix => (super::ex_docmd_retired::qf_get_size(cmdidx?) as i32).max(1),
        AddrDomain::Valid => (super::ex_docmd_retired::qf_get_valid_size(cmdidx?) as i32).max(1),
        AddrDomain::Relative | AddrDomain::Unsigned | AddrDomain::None => return None,
    })
}
/// Reads the address at the start of `text` (nvim's `get_address()`): its line, `i32::MAX` when
/// there is none, and its length with the blanks around it. A failure without text has already
/// been reported, or is reported by nobody.
pub(crate) fn reovim_get_address(
    text: &CStr,
    request: &AddressRequest,
) -> Result<(i32, usize), Option<&'static CStr>> {
    let AddressRequest {
        command,
        domain,
        skip,
        silent,
        to_other_file,
        count,
    } = *request;
    let bytes = text.to_bytes();
    let byte = |at: usize| bytes.get(at).copied().unwrap_or(0);
    let mut at = skipwhite_offset(bytes);
    let addr = AddrDomain::from_raw(domain);
    let only_lines = || match addr {
        Some(AddrDomain::Lines) => Ok(()),
        _ => Err(Some(reovim_cmd_addr_error(addr))),
    };
    let mut line = i32::MAX;
    loop {
        match byte(at) {
            kind @ (b'.' | b'$') => {
                at += 1;
                if matches!(
                    addr,
                    Some(AddrDomain::Relative | AddrDomain::Unsigned | AddrDomain::None)
                ) {
                    return Err(Some(reovim_cmd_addr_error(addr)));
                }
                line = if kind == b'$' {
                    last_address(command, addr).unwrap_or(line)
                } else {
                    current_address(command, addr)
                };
            }
            b'\'' => {
                let name = byte(at + 1);
                if name == 0 {
                    return Err(None);
                }
                only_lines()?;
                at += 2;
                if !skip {
                    let flag = id(if to_other_file && byte(at) == 0 {
                        29
                    } else {
                        30
                    });
                    let buffer = super::ranges::live_buffer();
                    let mark = native::mark_get(
                        buffer.raw(),
                        Some(super::ranges::live_window().raw()),
                        flag,
                        i32::from(name as i8),
                    );
                    line = if mark.is_some_and(|mark| mark.number != buffer.number()) {
                        super::ex_docmd_retired::mark_move_to(mark, 0);
                        window_cursor::cursor().line
                    } else {
                        marked_line(mark)?
                    };
                }
            }
            delimiter @ (b'/' | b'?') => {
                at += 1;
                only_lines()?;
                if skip {
                    at += skip_pattern(&text[at..], delimiter, crate::options::magic_isset());
                    at += usize::from(byte(at) == delimiter);
                } else {
                    let (found, len) = search_address(&text[at..], delimiter, line, silent)?;
                    line = found;
                    at += len;
                }
            }
            b'\\' => {
                at += 1;
                only_lines()?;
                let direction = byte(at);
                let pattern = match direction {
                    b'&' => id(35),
                    b'?' | b'/' => id(36),
                    _ => return Err(Some(c"E10: \\ should be followed by /, ? or &")),
                };
                if !skip {
                    line = search_last_pattern(direction == b'?', pattern, line).ok_or(None)?;
                }
                at += 1;
            }
            b'0'..=b'9' => {
                let (number, len) = reovim_base::text::getdigits_i64_bytes(&bytes[at..], false, 0);
                line = number as i32;
                at += len;
            }
            _ => {}
        }
        loop {
            at += skipwhite_offset(&bytes[at..]);
            let sign = match byte(at) {
                sign @ (b'-' | b'+') => {
                    at += 1;
                    sign
                }
                b'0'..=b'9' => b'+',
                _ => break,
            };
            if line == i32::MAX {
                line = current_address(command, addr);
            }
            let delta = if byte(at).is_ascii_digit() {
                let (delta, len) =
                    reovim_base::text::getdigits_i32_bytes(&bytes[at..], false, i32::MAX);
                if delta == i32::MAX {
                    return Err(Some(E_LINE_NUMBER_OUT_OF_RANGE));
                }
                at += len;
                delta
            } else {
                1
            };
            match addr {
                Some(AddrDomain::Relative) => return Err(Some(E_INVRANGE)),
                Some(AddrDomain::Loaded | AddrDomain::Buffers) => {
                    let offset = if sign == b'-' { -delta } else { delta };
                    line = reovim_cmd_buffer_count(domain, line, offset);
                }
                _ => {
                    if addr == Some(AddrDomain::Lines) && count >= 2 {
                        crate::fold::has_folding(
                            super::ranges::live_window(),
                            line,
                            None,
                            Some(&mut line),
                        );
                    }
                    if sign == b'-' {
                        line = line.wrapping_sub(delta);
                    } else if line >= 0 && delta >= i32::MAX - line {
                        return Err(Some(E_LINE_NUMBER_OUT_OF_RANGE));
                    } else {
                        line = line.wrapping_add(delta);
                    }
                }
            }
        }
        if !matches!(byte(at), b'/' | b'?') {
            return Ok((line, at));
        }
    }
}

/// The line where the pattern at the start of `text` matches, from `line` on when there is one, and
/// the length of the pattern with its offset.
fn search_address(
    text: &CStr,
    delimiter: u8,
    line: i32,
    silent: bool,
) -> Result<(i32, usize), Option<&'static CStr>> {
    let saved = window_cursor::cursor();
    let mut from = saved;
    if line > 0 && line != i32::MAX {
        from.line = line.min(lines());
    }
    from.col = if delimiter == b'/' && from.line > 0 {
        id(31)
    } else {
        0
    };
    window_cursor::set_cursor(from);
    reovim_base::editor_globals::set_searchcmdlen(0);
    let flags = if silent { id(32) } else { id(33) | id(34) };
    let direction = i32::from(delimiter);
    // SAFETY: The search only reads `text`, for its length and the NUL; it takes no operator and no
    // other arguments.
    let found = unsafe {
        super::ex_docmd_retired::do_search(
            ptr::null_mut(),
            direction,
            direction,
            text.as_ptr().cast_mut().cast(),
            text.count_bytes(),
            1,
            flags,
            ptr::null_mut(),
        )
    };
    let line = window_cursor::cursor().line;
    window_cursor::set_cursor(saved);
    if found == 0 {
        return Err(None);
    }
    let len = reovim_base::editor_globals::searchcmdlen();
    let len = usize::try_from(len).unwrap_or(0).min(text.count_bytes());
    Ok((line, len))
}

/// The line where the last pattern of kind `pattern` matches, from `line` on when there is one.
fn search_last_pattern(backwards: bool, pattern: i32, line: i32) -> Option<i32> {
    let mut pos = Position {
        line: if line != i32::MAX {
            line
        } else {
            window_cursor::cursor().line
        },
        col: if backwards { 0 } else { id(31) },
        extra: 0,
    };
    // SAFETY: The window and the buffer are the current ones, and the empty text stands for the last
    // pattern.
    let found = unsafe {
        super::ex_docmd_retired::searchit(
            super::ranges::cur_window(),
            super::ranges::cur_buffer(),
            &mut pos,
            ptr::null_mut(),
            id(if backwards { 37 } else { 38 }),
            c"".as_ptr().cast_mut().cast(),
            0,
            1,
            id(34),
            pattern,
            ptr::null_mut(),
        )
    };
    (found != 0).then_some(pos.line)
}

/// Emits the `:smile` banner when `cmd` is `"smile"`.
pub fn reovim_verify_command(cmd: &[u8]) {
    if cmd != b"smile" {
        return;
    }
    for text in SMILE {
        crate::message::msg_cstr(
            core::ffi::CStr::from_bytes_until_nul(text).unwrap_or_default(),
            id(39),
        );
    }
}
const SMILE:&[&[u8]]=&[
b" #xxn`          #xnxx`        ,+x@##@Mz;`        .xxxxxxxxxnz+,      znnnnnnnnnnnnnnnn.\0",
b" n###z          x####`      :x##########W+`      ,#############M;    W################.\0",
b" n####;         x####`    `z##############W:     ,################   W################.\0",
b" n####W.        x####`   ,W#################+    ,#################  W################.\0",
b" n#####n        x####`   @###################    ,#################i W################.\0",
b" n######i       x####`  .#########@W@########*   ,#################W`W################.\0",
b" n######@.      x####`  x######W*.  `;n#######:  ,####x,,,,:*M######iW###@:,,,,,,,,,,,`\0",
b" n#######n      x####` *######+`       :M#####M  ,####n      `x#####xW###@`\0",
b" n########*     x####``@####@;          `x#####i ,####n       ,#####@W###@`\0",
b" n########@     x####`*#####i            `M####M ,####n        x#########@`\0",
b" n#########     x####`M####z              :#####:,####n        z#########@`\0",
b" n#########*    x####,#####.               n####+,####n        n#########@`\0",
b" n####@####@,   x####i####x                ;####x,####n       `W#####@####+++++++++++i\0",
b" n####*#####M`  x#########*                `####@,####n       i#####MW###############W\0",
b" n####.######+  x####z####;                 W####,####n      i@######W###############W\0",
b" n####.`W#####: x####n####:                 M####:####@nnnnnW#######,W###############W\0",
b" n####. :#####M`x####z####;                 W####,#################z W###############W\0",
b" n####.  #######x#########*                `####W,################W` W###############W\0",
b" n####.  `M#####W####i####x                ;####x,###############W,  W####+**********i\0",
b" n####.   ,##########,#####.               n####+,##############n.   W###@`\0",
b" n####.    ##########`M####z              :#####:,###########Wz:     W###@`\0",
b" n####.    x#########`*#####i            `M####M ,####x.....`        W###@`\0",
b" n####.    ,@########``@####@;          `x#####i ,####n              W###@`\0",
b" n####.     *########` *#####@+`       ,M#####M  ,####n              W###@`\0",
b" n####.      x#######`  x######W*.  `;n######@:  ,####n              W###@,,,,,,,,,,,,`\0",
b" n####.      .@######`  .#########@W@########*   ,####n              W################,\0",
b" n####.       i######`   @###################    ,####n              W################,\0",
b" n####.        n#####`   ,W#################+    ,####n              W################,\0",
b" n####.        .@####`    .n##############W;     ,####n              W################,\0",
b" n####.         i####`      :x##########W+`      ,####n              W################,\0",
b" +nnnn`          +nnn`        ,+x@##@Mz;`        .nnnn+              zxxxxxxxxxxxxxxxx.\0",
b" \0",
b"                                                                                   ,+M@#Mi\0",
b"                                                                                 .z########\0",
b"                                                                                i@#########i\0",
b"                                                                              `############W`\0",
b"                                                                             `n#############i\0",
b"                                                                            `n##############n\0",
b"     ``                                                                     z###############@`\0",
b"    `W@z,                                                                  ##################,\0",
b"    *#####`                                                               i############@x@###i\0",
b"    ######M.                                                             :#############n`,W##+\0",
b"    +######@:                                                           .W#########M@##+  *##z\0",
b"    :#######@:                                                         `x########@#x###*  ,##n\0",
b"    `@#######@;                                                        z#########M*@nW#i  .##x\0",
b"     z########@i                                                      *###########WM#@#,  `##x\0",
b"     i##########+                                                    ;###########*n###@   `##x\0",
b"     `@#MM#######x,                                                 ,@#########zM,`z##M   `@#x\0",
b"      n##M#W#######n.               `.:i*+#zzzz##+i:.`             ,W#########Wii,`n@#@` n@##n\0",
b"      ;###@#x#######n         `,i#nW@#####@@WWW@@####@Mzi.        ,W##########@z.. ;zM#+i####z\0",
b"       x####nz########    .;#x@##@Wn#*;,.`      ``,:*#x@##M+,    ;@########xz@WM+#` `n@#######\0",
b"       ,@####M########xi#@##@Mzi,`                     .+x###Mi:n##########Mz```.:i  *@######*\0",
b"        *#####W#########ix+:`                             :n#############z:       `*.`M######i\0",
b"        i#W##nW@+@##@#M@;                                   ;W@@##########W,        i`x@#####,\0",
b"        `@@n@Wn#@iMW*#*:                                     `iz#z@######x.           M######`\0",
b"         z##zM###x`*, .`                                          `iW#####W;:`        +#####M\0",
b"         ,###nn##n`                                                ,#####x;`        ,;@######\0",
b"          x###xz#.                                                   in###+        `:######@.\0",
b"          ;####n+                                                    `Mnx##xi`   , zM#######\0",
b"          `W####+                i.                                   `.+x###@#. :n,z######:\0",
b"           z####@`              ;#:                                     .ii@###@;.*M*z####@`\0",
b"           i####M         `   `i@#,           ::                           +#n##@+@##W####n\0",
b"           :####x    ,i. ##xzM###@`     i.   .@@,                           .z####x#######*\0",
b"           ,###W;   i##Wz#########     :##   z##n                           ,@########x###:\0",
b"            n##n   `W###########M`;n,  i#x  ,###@i                           *W########W#@`\0",
b"           .@##+  `x###########@. z#+ .M#W``x#####n`                         `;#######@z#x\0",
b"           n###z :W############@  z#*  @##xM#######@n;                        `########nW+\0",
b"          ;####nW##############W :@#* `@#############*                        :########z@i`\0",
b"          M##################### M##:  @#############@:                       *W########M#\0",
b"         ;#####################i.##x`  W#############W,                       :n########zx\0",
b"         x####################@.`x;    @#############z.                       .@########W#\0",
b"        ,######################`       W###############x*,`                    W######zM#i\0",
b"        #######################:       z##################@x+*#zzi            `@#########.\0",
b"        W########W#z#M#########;       *##########################z            :@#######@`\0",
b"       `@#######x`;#z ,x#######;       z###########M###xnM@########*            :M######@\0",
b"       i########, x#@`  z######;       *##########i *#@`  `+########+`            n######.\0",
b"       n#######@` M##,  `W#####.       *#########z  ###;    z########M:           :W####n\0",
b"       M#######M  n##.   x####x        `x########:  z##+    M#########@;           .n###+\0",
b"       W#######@` :#W   `@####:         `@######W   i###   ;###########@.            n##n\0",
b"       W########z` ,,  .x####z           @######@`  `W#;  `W############*            *###;\0",
b"      `@#########Mi,:*n@####W`           W#######*   ..  `n#############i            i###x\0",
b"      .#####################z           `@#######@*`    .x############n:`            ;####.\0",
b"      :####################x`,,`        `W#########@x#+#@#############i              ,####:\0",
b"      ;###################x#@###xi`      *############################:              `####i\0",
b"      i##################+########M,      x##########################@`               W###i\0",
b"      *################@; @########@,     .W#########################@                x###:\0",
b"      .+M#############z.  M#########x      ,W########################@`               ####.\0",
b"      *M*;z@########x:    :W#######i        .M########################i               i###:\0",
b"      *##@z;#@####x:        :z###@i          `########################x               .###;\0",
b"      *#####n;#@##            ;##*             ,x#####################@`               W##*\0",
b"      *#######n;*            :M##W*,             *W####################`               n##z\0",
b"      i########@.         ,*n#######M*`           `###################M                *##M\0",
b"      i########n        `z#####@@#####Wi            ,M################;                ,##@`\0",
b"      ;WMWW@###*       .x##@ni.``.:+zW##z`           `n##############z                  @##,\0",
b"      .*++*i;;;.      .M#@+`          .##n            `x############x`                  n##i\0",
b"      :########*      x#W,              *#+            *###########M`                   +##+\0",
b"      ,#########     :#@:                ##:           #nzzzzzzzzzz.                    :##x\0",
b"      .#####Wz+`     ##+                 `MM`          .znnnnnnnnn.                     `@#@`\0",
b"      `@@ni;*nMz`    @W`                  :#+           .x#######n                       x##,\0",
b"       i;z@#####,   .#*                    z#:           ;;;*zW##;                       ###i\0",
b"       z########:   :#;                    `Wx          +###Wni;n.                       ;##z\0",
b"       n########W:  .#*                     ,#,        ;#######@+                        `@#M\0",
b"      .###########n;.MM                      n*        ;iM#######*                        x#@`\0",
b"      :#############@;;                      .n`      ,#W*iW#####W`                       +##,\0",
b"      ,##############.                        ix.    `x###M;#######                       ,##i\0",
b"      .#############@`                         x@n**#W######z;M###@.                       W##\0",
b"      .##############W:                        .x############@*;zW#;                       z#x\0",
b"      ,###############@;                        `##############@n*;.                       i#@\0",
b"      ,#################i                         :n##############W`                       .##,\0",
b"      ,###################`                         .+W##########W,                        `##i\0",
b"      :###################@zi,`                        ;zM@@@WMn*`                          @#z\0",
b"      :#######################@x+*i;;:i#M,                 ``                               M#W\0",
b"      ;################################@x.                                                  n##,\0",
b"      i#####################@W@@@@Wxz*:`                                                    *##+\0",
b"      *######################+```                                                           :##M\0",
b"      ########################M;                                                            `@##,\0",
b"      z#########################x,                                                           z###\0",
b"      n###########################n:                                                         ;##W`\0",
b"      x#############################Mz#++##*                                                 `W##i\0",
b"      M####################################@`                                                 ###x\0",
b"      W#####################################`                                                 .###,\0",
b"      @####################################M                                                   n##z\0",
b"      @##################z*i@WMMMx#x@#####,.                                                   :##@.\0",
b"     `#####################@xi`     `::,*                                                       x##+\0",
b"     .#####################@#M.                                                                 ;##@`\0",
b"     ,#####################:.                                                                    M##i\0",
b"     ;###################ni`                                                                     i##M\0",
b"     *#################W#`                                                                       `W##,\0",
b"     z#################@Wx+.                                                                      +###\0",
b"     x######################z.                                                                    .@#@`\0",
b"    `@#######################@;                                                                    z##;\0",
b"    :##########################:                                                                   :##z\0",
b"    +#########################W#                                                                    M#W\0",
b"    W################@n+*i;:,`                                                                      +##,\0",
b"   :##################WMxz+,                                                                        ,##i\0",
b"   n#######################W..,                                                                      W##\0",
b"  +#########################WW@+. .:.                                                                z#x\0",
b" `@#############################@@###:                                                               *#W\0",
b" #################################Wz:                                                                :#@\0",
b",@###############################i                                                                   .##\0",
b"n@@@@@@@#########################+                                                                   `##\0",
b"`      `.:.`.,:iii;;;;;;;;iii;;;:`       `.``                                                        `nW\0",
];

/// The line of a mark that a range names, or the message that tells why it has none.
fn marked_line(mark: Option<reovim_base::Mark>) -> Result<i32, Option<&'static core::ffi::CStr>> {
    native::mark_check(mark.as_ref())?;
    Ok(mark.map_or(0, |mark| mark.position.line))
}
