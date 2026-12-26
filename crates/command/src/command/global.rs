//! Global mark/execute passes, oldfile listing and substitution entry policy.
use super::{
    buffer_commands::{modifier_flags, set_modifier_flags},
    line_pattern::{Interrupted, LastPattern, LinePattern, Purpose, Wanted},
    printing::{current_cursor, reovim_sub_message, set_cursor_line_col},
    ranges::{live_buffer, live_window},
    sub_preview::Target,
    substitute_controller::reovim_do_sub,
    substitution::reovim_sub_delimiter,
};
use crate::{
    message::{emsg_cstr, msg_cstr, smsg_bytes},
    regex::split_pattern,
    storage::memline::{reovim_ml_clear_marked, reovim_ml_first_marked, reovim_ml_mark},
    value::{List, ValueRef},
};
use core::{ffi::c_int, ptr};
use reovim_base::editor_globals::{got_int, set_got_int};
use reovim_features::ex_command::ExCommand;
use std::ffi::CString;

/// `:browse`.
const CMOD_BROWSE: i32 = 64;
const CMD_EDIT: i32 = 133;
/// Go to the first non-blank, and to the wanted column with 'nostartofline'.
const BL_SOL_FIX: i32 = 5;

/// Why `:global` can not start.
#[derive(Debug, PartialEq, Eq)]
enum GlobalError {
    NestedRange,
    BackslashAlone,
    NoPattern,
    /// The delimiter is not allowed, which was reported.
    BadDelimiter,
}

impl GlobalError {
    fn report(&self) {
        let message = match self {
            Self::NestedRange => c"E147: Cannot do :global recursive with a range",
            Self::BackslashAlone => c"E10: \\ should be followed by /, ? or &",
            Self::NoPattern => c"E148: Regular expression missing from global",
            Self::BadDelimiter => return,
        };
        emsg_cstr(message);
    }
}

/// The argument of `:global`, `/pattern/command`.
#[derive(Debug, PartialEq, Eq)]
struct GlobalArgument {
    pattern: CString,
    /// What an empty pattern stands for.
    last: LastPattern,
    command: LineCommand,
}

/// The command that `:global` and `:folddoopen` run on each line. Copied, as it may change any
/// text while it runs.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct LineCommand(CString);

impl LineCommand {
    /// Without a command the line is printed.
    pub(super) fn new(text: &[u8]) -> Self {
        Self(match text {
            [] | [b'\n', ..] => c"p".to_owned(),
            _ => CString::new(text).unwrap_or_default(),
        })
    }
}

impl GlobalArgument {
    fn parse(
        text: &[u8],
        magic: bool,
        is_delimiter: impl FnOnce(u8) -> bool,
    ) -> Result<Self, GlobalError> {
        let (&first, rest) = text.split_first().ok_or(GlobalError::NoPattern)?;
        if first == b'\\' {
            let last = match rest.first() {
                Some(b'/' | b'?') => LastPattern::Search,
                Some(b'&') => LastPattern::Substitute,
                _ => return Err(GlobalError::BackslashAlone),
            };
            return Ok(Self::new(&[], last, &rest[1..]));
        }
        if !is_delimiter(first) {
            return Err(GlobalError::BadDelimiter);
        }
        let span = split_pattern(rest, first, magic);
        let command = rest.get(span.end + 1..).unwrap_or_default();
        Ok(Self::new(&span.pattern, LastPattern::Either, command))
    }

    fn new(pattern: &[u8], last: LastPattern, command: &[u8]) -> Self {
        Self {
            pattern: CString::new(pattern).unwrap_or_default(),
            last,
            command: LineCommand::new(command),
        }
    }
}

/// The lines `:global` still has to visit, first one first. The marks are in the current buffer's
/// text blocks, so they stay with their lines while commands add, delete and move lines.
pub(super) struct MarkedLines(());

impl MarkedLines {
    pub(super) fn mark(lines: &[i32]) -> Self {
        for &line in lines {
            reovim_ml_mark(line);
        }
        Self(())
    }
}

impl Iterator for MarkedLines {
    type Item = i32;

    fn next(&mut self) -> Option<i32> {
        let line = reovim_ml_first_marked();
        (line != 0).then_some(line)
    }
}

impl Drop for MarkedLines {
    fn drop(&mut self) {
        reovim_ml_clear_marked();
    }
}

/// `:global` and `:vglobal`: marks the lines first, then runs the command on each. Inside another
/// `:global` it works on the cursor line only.
pub(crate) fn reovim_ex_global(e: &mut ExCommand<'_>) {
    let nested = reovim_base::editor_globals::global_busy() != 0;
    if nested && (e.line1 != 1 || e.line2 != super::ranges::lines()) {
        GlobalError::NestedRange.report();
        return;
    }
    // After a second mark, as in `:1'>g/x/d`, the text of the command begins with that mark: nvim then
    // sees neither command and selects no line.
    let wanted = match e.cmd().first() {
        _ if e.forceit != 0 => Wanted::NotMatching,
        Some(b'v') => Wanted::NotMatching,
        Some(b'g') => Wanted::Matching,
        _ => Wanted::Neither,
    };
    let magic = crate::options::magic_isset();
    let argument = GlobalArgument::parse(e.arg(), magic, |first| {
        reovim_sub_delimiter(i32::from(first as i8)) != 0
    });
    let argument = match argument {
        Ok(argument) => argument,
        Err(error) => return error.report(),
    };
    let Some(mut pattern) = LinePattern::compile(&argument.pattern, argument.last, Purpose::Global)
    else {
        emsg_cstr(c"E476: Invalid command");
        return;
    };
    if nested {
        let line = current_cursor().line;
        if wanted.accepts(pattern.matches(line).unwrap_or(false)) {
            run_on_line(&argument.command, line);
        }
        return;
    }
    match pattern.select_lines(e.line1, e.line2, wanted) {
        Err(Interrupted) => {
            msg_cstr(reovim_base::errors::E_INTERR, 0);
        }
        Ok(lines) if lines.is_empty() => {
            let message: &[u8] = match wanted {
                Wanted::NotMatching => b"Pattern found in every line: ",
                Wanted::Matching | Wanted::Neither => b"Pattern not found: ",
            };
            smsg_bytes(0, &[message, pattern.text().to_bytes()].concat());
        }
        Ok(lines) => run_on_marked(MarkedLines::mark(&lines), &argument.command),
    }
}

fn run_on_line(command: &LineCommand, line: i32) {
    /// `DOCMD_NOWAIT`: no hit-enter prompt after the command.
    const NO_WAIT: c_int = 2;
    set_cursor_line_col(line, 0);
    super::services::run_command_with(&command.0, NO_WAIT);
}

/// Runs `command` on every marked line, then puts the cursor and the messages in order. The line
/// count is reported when the commands stayed in this buffer.
pub(super) fn run_on_marked(mut marked: MarkedLines, command: &LineCommand) {
    use super::ex_cmds_retired::{changed_line_abv_curs, printing_native};
    use super::ex_docmd_retired::{beginline, os_breakcheck, setpcmark};
    use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as check_cursor;
    use reovim_base::editor_globals as globals;

    let original = live_buffer().as_ptr();
    globals::set_msg_didout(true);
    globals::set_sub_nsubs(0);
    globals::set_sub_nlines(0);
    let old_count = super::ranges::lines();
    setpcmark();
    printing_native::set_need_kind(true);
    printing_native::set_need_begin(false);
    globals::set_global_busy(1);
    while !got_int()
        && let Some(line) = marked.next()
        && globals::global_busy() == 1
    {
        run_on_line(command, line);
        os_breakcheck();
    }
    globals::set_global_busy(0);
    if printing_native::need_begin() {
        beginline(BL_SOL_FIX);
    } else {
        check_cursor(live_window());
    }
    changed_line_abv_curs();
    if globals::msg_col() == 0 && globals::msg_scrolled() == 0 {
        globals::set_msg_didout(false);
    }
    if !reovim_sub_message(false) && live_buffer().as_ptr() == original {
        crate::message::msgmore_safe(super::ranges::lines() - old_count);
    }
}

/// Runs `f` with a shared reference to `v:oldfiles`, if it holds a live list.
fn with_old_files<R>(f: impl FnOnce(&List) -> R) -> Option<R> {
    // SAFETY: `v:oldfiles` is null or a live list on the editor main thread; `f` does not re-enter.
    unsafe { super::ex_docmd_retired::reovim_filename_oldfiles().as_ref() }.map(f)
}

/// The number of names in `v:oldfiles`, `None` when it has no list.
fn old_file_count() -> Option<i32> {
    with_old_files(List::len)
}

/// The name at `index` in `v:oldfiles` as it is now: showing a name can run a callback that
/// changes the list.
fn old_file(index: i32) -> Option<CString> {
    with_old_files(|list| {
        if !(0..list.len()).contains(&index) {
            return None;
        }
        let value = list.find(index)?;
        let mut numbuf = [0u8; 65];
        let bytes = ValueRef::from_value(value)
            .str_bytes(&mut numbuf)
            .unwrap_or(b"");
        Some(CString::new(bytes).unwrap_or_default())
    })
    .flatten()
}

/// `:oldfiles`: lists `v:oldfiles`. With `:browse` it then asks for a number and edits that file.
pub(crate) fn reovim_ex_oldfiles(e: &mut ExCommand<'_>) {
    use crate::message::{
        msg_clr_eos_safe, msg_outnum_safe, msg_outtrans_bytes, msg_putchar_safe, msg_puts_hl_bytes,
        msg_start_safe, msg_starthere_safe,
    };
    if old_file_count().is_none() {
        msg_cstr(c"No old files", 0);
        return;
    }
    msg_start_safe();
    reovim_base::editor_globals::set_msg_scroll(1);
    let mut index = 0;
    while !got_int()
        && let Some(name) = old_file(index)
    {
        index += 1;
        if crate::message::filtered_cstr(&name) {
            continue;
        }
        msg_outnum_safe(index);
        msg_puts_hl_bytes(b": ", 0, false);
        // Read again, as an item that is no string reports its error here a second time.
        let name = old_file(index - 1).unwrap_or(name);
        msg_outtrans_bytes(name.to_bytes(), 0, false);
        msg_clr_eos_safe();
        msg_putchar_safe(i32::from(b'\n'));
        super::ex_docmd_retired::os_breakcheck();
    }
    set_got_int(false);
    if modifier_flags() & CMOD_BROWSE == 0 {
        return;
    }
    reovim_base::editor_globals::set_quit_more(false);
    let number = super::services::prompt_for_input(None, 0, false);
    msg_starthere_safe();
    let Some(name) = number.checked_sub(1).and_then(old_file) else {
        return;
    };
    let mut name = crate::environment::expand::expand_env_owned(&name);
    name.push(0);
    e.set_cmdidx(CMD_EDIT);
    set_modifier_flags(modifier_flags() & !CMOD_BROWSE);
    e.with_arg(&mut name, |e| {
        super::editing::edit_command(e, ptr::null_mut())
    });
}

pub(crate) fn reovim_ex_substitute_entry(e: &mut ExCommand<'_>) {
    reovim_do_sub(e, crate::profile::reovim_profile_zero(), None);
}

/// Previews `:substitute` once its argument has a delimiter; the argument is left as it was.
pub(crate) fn reovim_ex_substitute_preview_entry(
    e: &mut ExCommand<'_>,
    namespace: i32,
    buffer: i32,
) -> i32 {
    if e.arg().first().is_none_or(u8::is_ascii_alphanumeric) {
        return 0;
    }
    let limit = reovim_base::option_values::REDRAWTIME.get();
    // SAFETY: The clock takes no arguments and only returns the time.
    let timeout = crate::profile::reovim_profile_setlimit(limit, crate::os_time::reovim_os_hrtime);
    let target = (namespace > 0).then_some(Target { namespace, buffer });
    e.restoring_arg(|e| reovim_do_sub(e, timeout, target))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &[u8]) -> Result<GlobalArgument, GlobalError> {
        GlobalArgument::parse(text, true, |first| !first.is_ascii_alphanumeric())
    }

    #[test]
    fn a_backslash_chooses_a_remembered_pattern() {
        for (text, last) in [
            (&b"\\/d"[..], LastPattern::Search),
            (b"\\?d", LastPattern::Search),
            (b"\\&d", LastPattern::Substitute),
        ] {
            assert_eq!(parse(text), Ok(GlobalArgument::new(b"", last, b"d")));
        }
        assert_eq!(parse(b"\\d"), Err(GlobalError::BackslashAlone));
        assert_eq!(parse(b"\\"), Err(GlobalError::BackslashAlone));
    }

    #[test]
    fn a_missing_pattern_or_delimiter_is_an_error() {
        assert_eq!(parse(b""), Err(GlobalError::NoPattern));
        assert_eq!(parse(b"abc"), Err(GlobalError::BadDelimiter));
    }

    #[test]
    fn no_command_prints_the_line() {
        assert_eq!(LineCommand::new(b"").0, c"p".to_owned());
        assert_eq!(LineCommand::new(b"\nd").0, c"p".to_owned());
        assert_eq!(LineCommand::new(b"d").0, c"d".to_owned());
    }
}
