//! One-command execution composes Rust parsing, range, argument and dispatch controllers.
use super::{
    arguments::*, dispatch::*, filename::*, lookup::*, normal::reovim_ex_profile_command,
    parser::*, ranges::*,
};
use crate::command::ex_docmd_retired::dispatch_native;
use crate::value::abi_types::SourceSlot;
use crate::{
    allocation::reovim_xfree,
    ex_eval::{
        cleanup::reovim_do_throw,
        conditionals::{ConditionalStack, flag},
        lifecycle::{reovim_do_errthrow, reovim_do_intthrow},
        pending::Return,
        reovim_aborting,
    },
};
use core::{ffi::CStr, ptr};
use reovim_base::{
    line_source::{LineSource, SourceKind},
    window_cursor,
};
use reovim_features::ex_command::{ExCommand, InCommandLoop};
use std::{borrow::Cow, ffi::CString};

fn id(i: usize) -> i32 {
    super::ex_docmd_retired::reovim_command_execution_ids[i]
}
/// The frame every Ex command runs in, whether `do_one_cmd` dispatches it or it is one
/// statement of a compiled function body: one more `ex_nesting_level`, and the `@` register
/// execution state put back when it ends, so a `getchar()`/`input()` inside the command
/// cannot end the register that is running it.
#[must_use = "a CommandFrame must be left with `leave`"]
pub(crate) struct CommandFrame {
    reg_exec: reovim_base::editor_globals::RegExecState,
}

impl CommandFrame {
    pub(crate) fn enter() -> Self {
        reovim_base::editor_globals::add_ex_nesting_level(1);
        Self {
            reg_exec: reovim_base::editor_globals::reg_exec_state(),
        }
    }

    pub(crate) fn leave(self) {
        reovim_base::editor_globals::restore_reg_exec_state(self.reg_exec);
        reovim_base::editor_globals::add_ex_nesting_level(-1);
    }
}

/// The command does not run, for this reason; `None` when there is nothing to tell the user.
type Refused = Option<CommandError>;

fn refused(text: &'static CStr) -> Refused {
    Some(Cow::Borrowed(text))
}

/// # Safety
/// `*line_end` is the NUL that ends `*cmdline`; it is left as the end of the returned command, or null
/// when that is not known. The caller frees `*cmdline`, and also what the command replaced it with.
/// `stack` is the live stack of the command loop.
pub(super) unsafe fn reovim_do_one_cmd(
    cmdline: *mut *mut u8,
    line_end: &mut *mut u8,
    flags: i32,
    stack: *mut ConditionalStack,
    source: Option<&dyn LineSource>,
) -> *mut u8 {
    let frame = CommandFrame::enter();
    let mut record = crate::value::abi_types::Exarg::new();
    record.line1 = 1;
    record.line2 = 1;
    record.cmdlinep = cmdline;
    record.line_end = *line_end;
    record.cstack = stack.cast();
    // SAFETY: The record ends with this call, before `source`. Its texts are in the line that the
    // caller owns, and its stack is the one of the command loop.
    let mut e = unsafe {
        record.cmd = *cmdline;
        record.line_kept = *cmdline;
        record.source = SourceSlot::lend(&source);
        ExCommand::new(&mut record)
    };
    let start = e.line_kept;
    let saved_mods = replace_modifiers(super::ex_docmd_retired::empty_native_modifiers());
    count_down_quit_more(source);
    // The end of the next command when the argument is cut off from it.
    let mut rest_end = ptr::null_mut();
    let error = match run_command(&mut e, flags, source, &mut rest_end) {
        Ok(error) | Err(error) => error,
    };
    let mut position = window_cursor::cursor();
    if position.line == 0 {
        position.line = 1;
        position.col = 0;
        window_cursor::set_cursor(position);
    }
    if let Some(mut error) = error
        && !error.is_empty()
        && reovim_base::editor_globals::did_emsg() == 0
    {
        if flags & id(0) != 0 {
            error = error_with_command(&error, e.line());
        }
        crate::message::emsg_cstr(&error);
    }
    let known = usize::try_from(e.cmdidx)
        .ok()
        .filter(|_| e.cmdidx != super::lookup::count());
    let name = known.map_or(ptr::null(), |at| {
        super::lookup::commands()[at].name.as_ptr()
    });
    reovim_do_errthrow(Some(e.conditionals()), name.cast());
    if let Some(mut mods) = restore_modifiers(saved_mods) {
        reovim_undo_cmdmod(&mut mods);
    }
    if e.at_end_of_line() {
        e.set_next_in_cmd(None);
    }
    if rest_end.is_null() {
        rest_end = e.line_end;
    }
    let kept = e.line_start() == start.cast_const();
    *line_end = if kept && (start..=rest_end).contains(&e.nextcmd) {
        rest_end
    } else {
        ptr::null_mut()
    };
    frame.leave();
    let next = e.nextcmd;
    // SAFETY: Null or the line that `:function` gave to the record; nothing uses it any more.
    unsafe { reovim_xfree(e.cmdline_tofree.cast()) };
    next
}

/// One command less until `:quit` asks again about the files that were not edited yet.
fn count_down_quit_more(source: Option<&dyn LineSource>) {
    let left = super::ex_docmd_retired::quitmore();
    let kind = source.map(LineSource::kind);
    if left != 0 && !matches!(kind, Some(SourceKind::Function | SourceKind::Autocommand)) {
        super::ex_docmd_retired::set_quitmore(left - 1);
    }
}

/// The steps of one command: modifiers, name, range, checks, argument, run. `Ok` has the error that
/// the handler left.
fn run_command(
    e: &mut ExCommand<'_>,
    flags: i32,
    source: Option<&dyn LineSource>,
    rest_end: &mut *mut u8,
) -> Result<Refused, Refused> {
    if e.first_of_cmd() == b'#' && e.cmd().starts_with(b"#!") {
        return Err(None);
    }
    let mut mods = None;
    let parsed = reovim_parse_modifiers(e, &mut mods, false);
    if let Some(mods) = mods {
        let mut running = super::ex_docmd_retired::empty_native_modifiers();
        mods.store(&mut running);
        if parsed == Ok(true) {
            reovim_apply_cmdmod(&mut running);
        }
        replace_modifiers(running);
    }
    if !parsed.map_err(|text| text.map(Cow::Borrowed))? {
        return Err(None);
    }
    find_command(e, flags, source)?;
    let runs = e.skip == 0;
    let ni = reovim_cmd_is_ni(e.cmdidx);
    take_bang(e);
    if runs {
        check_allowed(e, ni)?;
    }
    if !ni && e.argt & 2 == 0 && e.forceit != 0 {
        return Err(refused(c"E477: No ! allowed"));
    }
    if runs && !ni && e.argt & 1 != 0 {
        check_range(e, flags)?;
    }
    complete_range(e);
    if super::filename::may_run_program(e.cmdidx) {
        reovim_replace_makeprg(e);
    }
    take_argument(e, ni, rest_end)?;
    if reovim_skip_command(e) {
        return Err(None);
    }
    let (_, error) = reovim_execute_cmd_body(e, false)?;
    if reovim_base::editor_globals::need_rethrow() {
        reovim_do_throw(e.conditionals());
    } else if reovim_base::editor_globals::check_cstack() {
        let body = source.and_then(LineSource::body);
        if body.is_some_and(|body| body.is_script() && body.state.finished.get()) {
            super::ex_docmd_retired::do_finish(e, true);
        } else if body.is_some_and(|body| body.is_function())
            && super::ex_docmd_retired::current_func_returned()
        {
            super::ex_docmd_retired::do_return(e.conditionals(), Return::Again);
        }
    }
    reovim_base::editor_globals::set_need_rethrow(false);
    reovim_base::editor_globals::set_check_cstack(false);
    Ok(error)
}

/// Finds which command it is and reads its range. The argument starts behind the name then.
fn find_command(
    e: &mut ExCommand<'_>,
    flags: i32,
    source: Option<&dyn LineSource>,
) -> Result<(), Refused> {
    let skip = reovim_base::editor_globals::did_emsg() != 0
        || reovim_base::editor_globals::got_int()
        || reovim_base::editor_globals::did_throw()
        || e.conditionals()
            .top()
            .is_some_and(|level| !level.is(flag::ACTIVE));
    e.set_skip(i32::from(skip));
    let mut name_end = reovim_cmd_after_range(e);
    if let Some(end) = name_end {
        e.set_arg_in_cmd(end);
    }
    // A range moves the start of the command, and the message for an unknown one shows it all.
    let unknown = (e.cmdidx == super::lookup::count() && e.skip == 0).then(|| e.cmd().to_vec());
    reovim_ex_profile_command(e, source);
    if !reovim_base::editor_globals::exiting() {
        super::ex_docmd_retired::dbg_check_breakpoint(e);
    }
    if e.skip == 0 && reovim_base::editor_globals::got_int() {
        e.set_skip(1);
        reovim_do_intthrow(e.conditionals());
    }
    if let Some(domain) = reovim_cmd_address_domain(e.cmdidx, || name_end.map(|_| e.arg())) {
        e.set_addr_type(domain);
    }
    reovim_parse_address(e, false).map_err(|text| text.map(Cow::Borrowed))?;
    // A name starts with a letter, behind all of these: nothing else is asked for most commands.
    if e.first_of_cmd() <= b':' {
        e.skip_in_cmd(|byte| matches!(byte, b' ' | b'\t' | b':'));
    }
    let first = e.first_of_cmd();
    if matches!(first, 0 | b'"' | b'|' | b'\n') {
        if matches!(first, b'|' | b'\n') {
            e.set_next_in_cmd(Some(1));
        }
        let error = (e.skip == 0)
            .then(|| reovim_range_without_command(e))
            .flatten();
        return Err(error.map(Cow::Borrowed));
    }
    if name_end.is_some()
        && e.cmdidx == super::lookup::count()
        && e.skip == 0
        && first.is_ascii_uppercase()
        && crate::autocmd::dispatch::direct::has_event(id(15))
    {
        name_end = define_command(e);
        if let Some(end) = name_end {
            e.set_arg_in_cmd(end);
        }
    }
    if name_end.is_none() {
        return Err((e.skip == 0).then_some(E_AMBIGUOUS.into()));
    }
    if e.cmdidx == super::lookup::count() {
        let command = unknown.filter(|_| e.skip == 0).ok_or(None)?;
        reovim_base::editor_globals::set_did_emsg_syntax(true);
        reovim_verify_command(&command);
        return Err(Some(if flags & id(0) == 0 {
            error_with_command(E_NOT_A_COMMAND, &command)
        } else {
            E_NOT_A_COMMAND.into()
        }));
    }
    Ok(())
}

/// Lets the `CmdUndefined` autocommands define the command and looks again. Gives the end of its
/// name, or `None` when it is ambiguous.
fn define_command(e: &mut ExCommand<'_>) -> Option<usize> {
    let text = e.cmd();
    let length = text
        .iter()
        .take_while(|byte| byte.is_ascii_alphanumeric())
        .count();
    let name = CString::new(&text[..length]).unwrap_or_default();
    let undefined =
        crate::autocmd::AutoEvent::new(id(15), reovim_base::buffer_store::BufferNumber::NONE)
            .named(Some(name.as_c_str()))
            .file(Some(name.as_c_str()))
            .forced();
    if !crate::autocmd::fire(undefined) || reovim_aborting() {
        return Some(0);
    }
    reovim_cmd_find_ex_command(e.cmd()).store(e)
}

/// Whether the command may run now: in the sandbox, this buffer, this window and with a range.
fn check_allowed(e: &ExCommand<'_>, ni: bool) -> Result<(), Refused> {
    if reovim_base::editor_globals::sandbox() != 0 && e.argt & 0x40000 == 0 {
        return Err(refused(c"E48: Not allowed in sandbox"));
    }
    let buffer = super::ranges::live_buffer();
    if buffer.modifiable() == 0
        && e.argt & 0x100000 != 0
        && !(!buffer
            .read(reovim_state::typed_refs::buf::TERMINAL)
            .is_null()
            && (e.cmdidx == id(1) || e.cmdidx == id(2)))
    {
        return Err(refused(c"E21: Cannot make changes, 'modifiable' is off"));
    }
    if e.cmdidx >= 0 {
        if reovim_base::editor_globals::cmdwin_type() != 0 && e.argt & 0x80000 == 0 {
            return Err(refused(
                c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits",
            ));
        }
        if dispatch_native::text_locked() && e.argt & 0x1000000 == 0 {
            return Err(refused(
                crate::command::ex_docmd_retired::reovim_dispatch_locked_message(),
            ));
        }
    }
    if e.argt & 0x80000 == 0
        && !(3..6).any(|i| e.cmdidx == id(i))
        && e.cmdidx >= 0
        && dispatch_native::buffer_locked()
    {
        return Err(None);
    }
    if !ni && e.argt & 1 == 0 && e.addr_count > 0 {
        return Err(refused(c"E481: No range allowed"));
    }
    Ok(())
}

/// Swaps a backwards range when the user agrees, and refuses a range that is not there.
fn check_range(e: &mut ExCommand<'_>, flags: i32) -> Result<(), Refused> {
    if reovim_base::editor_globals::global_busy() == 0 && e.line1 > e.line2 {
        if reovim_base::editor_globals::msg_silent() == 0 {
            if flags & id(0) != 0 || reovim_base::editor_globals::exmode_active() {
                return Err(refused(c"E493: Backwards range given"));
            }
            if super::ex_docmd_retired::reovim_command_execution_ask() != i32::from(b'y') {
                return Err(None);
            }
        }
        e.set_lines((e.line2, e.line1));
    }
    reovim_cmd_invalid_range(e).map_or(Ok(()), |text| Err(refused(text)))
}

/// Fills in what the range leaves open, and moves it over closed folds.
fn complete_range(e: &mut ExCommand<'_>) {
    let domain = AddrDomain::from_raw(e.addr_type);
    if domain == Some(AddrDomain::Other) && e.addr_count == 0 {
        e.set_line2(1);
    }
    reovim_cmd_correct_range(e);
    if (e.argt & 0x40 != 0 || e.addr_count >= 2)
        && reovim_base::editor_globals::global_busy() == 0
        && domain == Some(AddrDomain::Lines)
    {
        range_over_folds(e);
    }
}

/// Makes the range start and end at the ends of the closed folds it touches.
pub(super) fn range_over_folds(e: &mut ExCommand<'_>) {
    let window = super::ranges::live_window();
    let (mut first, mut last) = (e.line1, e.line2);
    crate::fold::has_folding(window, e.line1, Some(&mut first), None);
    crate::fold::has_folding(window, e.line2, None, Some(&mut last));
    e.set_lines((first, last));
}

/// Reads what the command takes in front of its argument and ends the argument before the next
/// command.
fn take_argument(e: &mut ExCommand<'_>, ni: bool, rest_end: &mut *mut u8) -> Result<(), Refused> {
    if e.cmdidx == id(5) && e.first_of_arg() != 0 && dispatch_native::buffer_locked() {
        return Err(None);
    }
    if e.argt & 0x20000 != 0 {
        while e.first_of_arg() == b'+' && e.arg().starts_with(b"++") {
            if !reovim_cmd_getargopt(e) && !ni {
                return Err(refused(c"E474: Invalid argument"));
            }
        }
    }
    take_filter_or_amount(e)?;
    if e.argt & 0x4000 != 0 && e.usefilter == 0 {
        reovim_cmd_getargcmd(e);
    }
    if e.argt & 0x100 != 0 && e.usefilter == 0 {
        *rest_end = reovim_separate_nextcmd(e);
    } else if e.cmdidx == id(6) || (12..15).any(|i| e.cmdidx == id(i)) || e.usefilter != 0 {
        *rest_end = end_at_newline(e);
    }
    if e.argt & 0x20 != 0 && e.addr_count == 0 {
        e.set_lines(reovim_cmd_all_range(e));
    }
    reovim_cmd_parse_register(e);
    reovim_cmd_parse_count(e, true).map_err(refused)?;
    if e.argt & 0x200000 != 0 {
        reovim_cmd_get_flags(e);
    }
    let first = e.first_of_arg();
    let has_text = match first {
        0 | b'"' => false,
        b'|' => e.argt & 0x100 == 0,
        _ => true,
    };
    if !ni && e.argt & 4 == 0 && has_text {
        return Err(Some(super::services::error_with_arg(
            b"E488: Trailing characters: %s",
            e.arg(),
        )));
    }
    if !ni && e.argt & 0x80 != 0 && first == 0 {
        return Err(refused(c"E471: Argument required"));
    }
    Ok(())
}

/// Reads the `>>` of `:write`, the `!` of `:write` and `:read`, and how many `>` or `<` there are.
fn take_filter_or_amount(e: &mut ExCommand<'_>) -> Result<(), Refused> {
    if e.cmdidx == id(7) || e.cmdidx == id(8) {
        let first = e.first_of_arg();
        if first == b'>' {
            if !e.arg().starts_with(b">>") {
                return Err(refused(c"E494: Use w or w>>"));
            }
            e.advance_arg(2);
            e.advance_arg(skipwhite_offset(e.arg()));
            e.set_append();
        } else if first == b'!' && e.cmdidx == id(7) {
            e.advance_arg(1);
            e.set_usefilter();
        }
    } else if e.cmdidx == id(9) {
        if e.forceit != 0 {
            e.set_usefilter();
            e.set_forceit(0);
        } else if e.first_of_arg() == b'!' {
            e.advance_arg(1);
            e.set_usefilter();
        }
    } else if e.cmdidx == id(10) || e.cmdidx == id(11) {
        let shift = e.cmd().first().copied();
        let more = e
            .arg()
            .iter()
            .take_while(|&&byte| Some(byte) == shift)
            .count();
        e.set_amount(1 + more as i32);
        e.advance_arg(more);
        e.advance_arg(skipwhite_offset(e.arg()));
    }
    Ok(())
}

/// Ends the argument of a command that takes a `|` as text at the first newline without a
/// backslash; the backslash of any other one is dropped. Returns the end of the line when it cuts.
fn end_at_newline(e: &mut ExCommand<'_>) -> *mut u8 {
    let mut from = 0;
    while let Some(found) = e.arg()[from..].iter().position(|&byte| byte == b'\n') {
        let at = from + found;
        if at == 0 || e.arg()[at - 1] != b'\\' {
            return e.end_arg_before_next(at);
        }
        e.drop_arg_byte(at - 1);
        from = at;
    }
    ptr::null_mut()
}
