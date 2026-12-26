//! `:if`, `:while`, `:for`, `:try` and the commands that divide, leave and end them; `:throw`, `:eval`.
use super::{
    RewindTarget,
    cleanup::{cleanup_conditionals, reovim_do_throw},
    conditionals::{Conditional, ConditionalStack, LoopItems, flag, loop_flag, pending},
    lifecycle::{reovim_do_intthrow, throw_text},
    missing_end,
    pending::{Held, reovim_report_make_pending},
    retired, rewind_conditionals,
    upcalls::reovim_upcall_l4e_x_loop_items,
};
use crate::{
    ex_command::{ExCommand, InCommandLoop},
    upcalls_l4_eval as l4e,
    value::{TypedPayload, Value, expr_types::EvalArg},
};
use core::{ffi::c_void, ptr};

/// Evaluates the argument as a condition. `None` when `skip` only parses it, or it failed.
fn condition(command: &mut ExCommand<'_>, skip: bool) -> Option<bool> {
    let mut failed = false;
    let text = command.arg;
    // SAFETY: `text` is the NUL-terminated argument of the live command record; the evaluator
    // stores the command that follows the expression in that record.
    let result = unsafe {
        l4e::reovim_upcall_l4e_x_eval_to_bool(
            ptr::null(),
            text,
            &mut failed,
            command.as_mut_ptr().cast(),
            skip,
            false,
        )
    };
    (!skip && !failed).then_some(result)
}

pub fn reovim_ex_eval(command: &mut ExCommand<'_>) {
    let mut value = Value::new(TypedPayload::Unknown);
    let mut context = EvalArg::for_command(command.skip != 0);
    let text = command.arg;
    // SAFETY: `text` is the NUL-terminated argument of the live command record, and `value` holds
    // an initialized value for the evaluator to write and for the clear that follows.
    unsafe {
        if l4e::reovim_upcall_l4e_x_eval0(
            ptr::null(),
            text,
            &mut value,
            command.as_mut_ptr().cast(),
            &mut context,
        ) == 1
        {
            crate::value::control::clear::reovim_value_clear_full(&mut value);
        }
    }
}

pub fn reovim_ex_if(command: &mut ExCommand<'_>) {
    let stack = command.conditionals();
    if stack.is_full() {
        command.set_error(c"E579: :if nesting too deep");
        return;
    }
    stack.push(Conditional::new(0));
    let skip = stack.skips();
    let flags = match condition(command, skip) {
        Some(true) => flag::ACTIVE | flag::TRUE,
        Some(false) => 0,
        // The parts after this one do not run either.
        None => flag::TRUE,
    };
    set_top_flags(command, flags);
}

fn set_top_flags(command: &mut ExCommand<'_>, flags: i32) {
    if let Some(level) = command.conditionals().top_mut() {
        level.flags = flags;
    }
}

/// Lets the debugger stop at a command that was skipped, and throws the interrupt it raised.
fn debug_skipped(command: &mut ExCommand<'_>) -> bool {
    retired::reovim_ex_command_debug(command) && reovim_do_intthrow(command.conditionals())
}

/// The flags of the innermost conditional when it is an `:if`.
fn top_if(stack: &ConditionalStack) -> Option<i32> {
    stack
        .top()
        .filter(|level| !level.is(flag::LOOP | flag::TRY))
        .map(|level| level.flags)
}

pub fn reovim_ex_endif(command: &mut ExCommand<'_>) {
    reovim_base::editor_globals::set_did_endif(true);
    let Some(flags) = top_if(command.conditionals()) else {
        command.set_error(c"E580: :endif without :if");
        return;
    };
    if flags & flag::TRUE == 0 {
        debug_skipped(command);
    }
    command.conditionals().pop();
}

pub fn reovim_ex_else(command: &mut ExCommand<'_>) {
    let is_else = command.cmdidx == retired::CMD_ELSE;
    let mut skip = command.conditionals().skips();
    let open = top_if(command.conditionals());
    let misplaced = match open {
        None if is_else => Some(c"E581: :else without :if"),
        None => Some(c"E582: :elseif without :if"),
        Some(flags) if flags & flag::ELSE == 0 => None,
        Some(_) if is_else => Some(c"E583: Multiple :else"),
        Some(_) => Some(c"E584: :elseif after :else"),
    };
    if let Some(message) = misplaced {
        command.set_error(message);
        if is_else {
            return;
        }
        skip = true;
    }
    if skip || open.is_some_and(|flags| flags & flag::TRUE != 0) {
        if misplaced.is_none() {
            set_top_flags(command, flag::TRUE);
        }
        skip = true;
    } else {
        set_top_flags(command, flag::ACTIVE);
    }
    if !skip && retired::reovim_ex_command_debug(command) && reovim_base::editor_globals::got_int()
    {
        reovim_do_intthrow(command.conditionals());
        skip = true;
    }
    if is_else {
        if let Some(level) = command.conditionals().top_mut() {
            level.flags |= flag::ELSE;
        }
        return;
    }
    let first = command.arg().first().copied().unwrap_or(0);
    let result = if skip && first != b'"' && reovim_base::text::ends_excmd_byte(i32::from(first)) {
        retired::reovim_ex_command_expression_error(command.arg_cstr());
        None
    } else {
        condition(command, skip)
    };
    match result {
        Some(true) => set_top_flags(command, flag::ACTIVE | flag::TRUE),
        Some(false) => set_top_flags(command, 0),
        None if misplaced.is_none() => set_top_flags(command, flag::TRUE),
        None => {}
    }
}

/// Gives the loop variables of `command` the next of `items`, which are gone when there is none or
/// that failed. `None` when the loop is skipped.
fn next_items(
    command: &mut ExCommand<'_>,
    skip: bool,
    items: &mut Option<Box<dyn LoopItems>>,
) -> Option<bool> {
    if skip {
        return None;
    }
    let header = command.arg_cstr();
    let assigned = items
        .as_mut()
        .is_some_and(|items| items.assign_next(header));
    if !assigned {
        *items = None;
    }
    Some(assigned)
}

pub fn reovim_ex_while(command: &mut ExCommand<'_>) {
    let is_while = command.cmdidx == retired::CMD_WHILE;
    let kind = if is_while { flag::WHILE } else { flag::FOR };
    let stack = command.conditionals();
    if stack.is_full() {
        command.set_error(c"E585: :while/:for nesting too deep");
        return;
    }
    // A loop that jumped back here is still open.
    let again = stack.loop_flags & loop_flag::HAD_LOOP != 0;
    if !again {
        stack.push(Conditional::new(kind));
        stack.loop_level += 1;
    }
    let skip = stack.skips();
    // The items are out of the stack while the assignment runs.
    let mut items = None;
    if again && let Some(level) = stack.top_mut() {
        level.flags = kind;
        items = level.items.take();
    }
    let result = if is_while {
        condition(command, skip)
    } else if again {
        next_items(command, skip, &mut items)
    } else {
        items = reovim_upcall_l4e_x_loop_items(command, skip);
        items
            .is_some()
            .then(|| next_items(command, skip, &mut items))
            .flatten()
    };
    let stack = command.conditionals();
    if result == Some(true) {
        stack.loop_flags ^= loop_flag::HAD_LOOP;
    } else {
        stack.loop_flags &= !loop_flag::HAD_LOOP;
    }
    if let (Some(run), Some(level)) = (result, stack.top_mut()) {
        level.flags |= if run {
            flag::ACTIVE | flag::TRUE
        } else {
            flag::TRUE
        };
        level.items = items;
    }
}

/// Makes the conditionals up to the innermost loop inactive. When the `:finally` clause of a `:try`
/// in that loop must run first, `action` waits for its end and the result is `None`.
fn leave_to_loop(command: &mut ExCommand<'_>, inclusive: bool, action: i8) -> Option<usize> {
    let stack = command.conditionals();
    let at = cleanup_conditionals(stack, flag::LOOP, inclusive)?;
    let level = stack.level_mut(at)?;
    if level.is(flag::LOOP) {
        return Some(at);
    }
    level.pending = action;
    reovim_report_make_pending(Held::from_flags(i32::from(action)));
    None
}

pub fn reovim_ex_continue(command: &mut ExCommand<'_>) {
    let stack = command.conditionals();
    if stack.loop_level <= 0 || stack.is_empty() {
        command.set_error(c"E586: :continue without :while or :for");
    } else if let Some(at) = leave_to_loop(command, false, pending::CONTINUE) {
        let stack = command.conditionals();
        rewind_conditionals(stack, at + 1, RewindTarget::Try);
        stack.loop_flags |= loop_flag::HAD_CONTINUE;
    }
}

pub fn reovim_ex_break(command: &mut ExCommand<'_>) {
    let stack = command.conditionals();
    if stack.loop_level <= 0 || stack.is_empty() {
        command.set_error(c"E587: :break without :while or :for");
    } else {
        leave_to_loop(command, true, pending::BREAK);
    }
}

pub fn reovim_ex_endwhile(command: &mut ExCommand<'_>) {
    let (missing, kind) = if command.cmdidx == retired::CMD_ENDWHILE {
        (c"E588: :endwhile without :while", flag::WHILE)
    } else {
        (c"E588: :endfor without :for", flag::FOR)
    };
    let stack = command.conditionals();
    let Some(level) = stack.top().filter(|_| stack.loop_level > 0) else {
        command.set_error(missing);
        return;
    };
    let flags = level.flags;
    if flags & flag::LOOP == 0 {
        // The loop to end is around the innermost conditional, unless a `:try` block is.
        let mut at = stack.len() - 1;
        let mut in_try_block = false;
        while at > 0 && !in_try_block && !stack.level(at).is_some_and(|level| level.is(kind)) {
            in_try_block = stack
                .level(at)
                .is_some_and(|level| level.is(flag::TRY) && !level.is(flag::FINALLY));
            at -= 1;
        }
        if in_try_block {
            command.set_error(missing);
            return;
        }
        cleanup_conditionals(stack, flag::LOOP, false);
        rewind_conditionals(stack, at + 1, RewindTarget::Try);
        if flags & flag::TRY == 0 {
            command.set_error(c"E171: Missing :endif");
        } else if flags & flag::FINALLY != 0 {
            command.set_error(c"E600: Missing :endtry");
        }
        command.conditionals().loop_flags |= loop_flag::HAD_ENDLOOP;
    } else {
        stack.loop_flags |= loop_flag::HAD_ENDLOOP;
        if flags & kind == 0 {
            command.set_error(if flags & flag::WHILE != 0 {
                c"E732: Using :endfor with :while"
            } else {
                c"E733: Using :endwhile with :for"
            });
        }
        if flags & flag::TRUE != 0 && flags & flag::ACTIVE == 0 {
            debug_skipped(command);
        }
    }
}

pub fn reovim_ex_throw(command: &mut ExCommand<'_>) {
    if matches!(command.arg().first(), None | Some(b'|' | b'\n')) {
        crate::message::emsg_cstr(c"E471: Argument required");
        return;
    }
    let skip = command.skip != 0;
    let text = command.arg;
    // SAFETY: `text` is the NUL-terminated argument of the live command record; the evaluator
    // returns null or a string that is the caller's.
    let thrown = unsafe {
        let value = l4e::reovim_upcall_l4e_x_eval_to_string_skip(
            ptr::null(),
            text,
            command.as_mut_ptr().cast(),
            skip,
        );
        !skip && !value.is_null() && throw_text(value)
    };
    if thrown {
        reovim_do_throw(command.conditionals());
    }
}

pub fn reovim_ex_try(command: &mut ExCommand<'_>) {
    let stack = command.conditionals();
    if stack.is_full() {
        command.set_error(c"E601: :try nesting too deep");
        return;
    }
    stack.push(Conditional::new(flag::TRY));
    stack.try_level += 1;
    if stack.skips() {
        return;
    }
    if let Some(level) = stack.top_mut() {
        level.flags |= flag::ACTIVE | flag::TRUE;
        // ":silent!" around ":try" is for ":try" itself, not for the commands inside.
        let silent = reovim_base::editor_globals::emsg_silent();
        if silent != 0 {
            level.silent = Some(silent);
            level.flags |= flag::SILENT;
            reovim_base::editor_globals::set_emsg_silent(0);
        }
    }
}

pub fn reovim_ex_endfunction() {
    retired::reovim_ex_command_endfunction();
}
