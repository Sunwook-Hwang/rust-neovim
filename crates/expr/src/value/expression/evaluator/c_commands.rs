//! The Ex commands that nvim exports by name, for a C caller, which passes an `exarg_T`. Our own code
//! runs the functions of [`vars`] and [`debugger`] with an [`ExCommand`].
use super::{debugger, vars};
use crate::value::ex_command::{ExCommand, Exarg};
use core::ffi::c_void;
use reovim_base::cstr_arg::CStrArg;
use reovim_base::heap_text::HeapText;
use reovim_base::line_source::{LineSource, SourceLine};

/// nvim's `LineGetter`.
type GetLine = extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> Option<HeapText>;

/// nvim's `exarg_T`. Only C makes one.
#[repr(C)]
pub struct CommandArguments<'a> {
    arg: Option<CStrArg<'a>>,
    args: *mut c_void,
    arg_lengths: *mut c_void,
    arg_count: usize,
    next: *const u8,
    cmd: *mut u8,
    line: Option<&'a Option<CStrArg<'a>>>,
    line_to_free: *mut u8,
    index: i32,
    flags_of_command: u32,
    skip: i32,
    force: i32,
    address_count: i32,
    line1: i32,
    line2: i32,
    address_type: i32,
    flags: i32,
    edit_command: *mut u8,
    edit_line: i32,
    append: i32,
    use_filter: i32,
    amount: i32,
    register: i32,
    force_binary: i32,
    read_edit: i32,
    make_directory: i32,
    force_format: i32,
    force_encoding: i32,
    bad_character: i32,
    user_index: i32,
    error: *mut u8,
    get_line: Option<GetLine>,
    cookie: *mut c_void,
    stack: *mut c_void,
}

const _: () = {
    use core::mem::offset_of;
    assert!(size_of::<CommandArguments<'_>>() == 192);
    assert!(offset_of!(CommandArguments<'_>, index) == 64);
    assert!(offset_of!(CommandArguments<'_>, edit_command) == 104);
    assert!(offset_of!(CommandArguments<'_>, get_line) == 168);
};

/// The lines that the caller of C gives.
struct CallerLines {
    get: GetLine,
    cookie: *mut c_void,
}

impl LineSource for CallerLines {
    fn next_line(&self, prompt: i32, indent: i32, join: bool) -> Option<SourceLine> {
        let line = (self.get)(prompt, self.cookie, indent, join)?;
        Some(SourceLine::copy_of(line.to_bytes()))
    }
}

/// Runs `command` with a copy of the text and the numbers in `arguments`, and says there where the
/// command behind it starts.
fn run(arguments: Option<&mut CommandArguments<'_>>, command: impl FnOnce(ExCommand<'_>)) {
    let Some(arguments) = arguments else {
        return;
    };
    let lines = arguments.get_line.map(|get| CallerLines {
        get,
        cookie: arguments.cookie,
    });
    let mut record = Exarg::new();
    // The argument is a part of the whole line when the caller gives that.
    let line = arguments.line.copied().flatten().into_iter();
    let part = line.chain(arguments.arg).find_map(|line| {
        let at = arguments
            .arg?
            .as_ptr()
            .addr()
            .checked_sub(line.as_ptr().addr())?;
        (at <= line.text().count_bytes()).then_some((line, at))
    });
    if let Some((line, at)) = part {
        record.set_line_of_words(line.text().to_bytes_with_nul().to_vec(), 0, at, None);
    }
    record.cmdidx = arguments.index;
    record.argt = arguments.flags_of_command;
    record.skip = arguments.skip;
    record.forceit = arguments.force;
    record.addr_count = arguments.address_count;
    (record.line1, record.line2) = (arguments.line1, arguments.line2);
    let source = lines.as_ref().map(|lines| lines as &dyn LineSource);
    command(ExCommand::new(&mut record, source, None));
    let (_, next, _) = record.take_line();
    arguments.next = match (part, next) {
        (Some((line, _)), Some(next)) => line.as_ptr().cast::<u8>().wrapping_add(next),
        _ => core::ptr::null(),
    };
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn ex_let(arguments: Option<&mut CommandArguments<'_>>) {
    run(arguments, vars::ex_let);
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn ex_unlet(arguments: Option<&mut CommandArguments<'_>>) {
    run(arguments, vars::ex_unlet);
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn ex_lockvar(arguments: Option<&mut CommandArguments<'_>>) {
    run(arguments, vars::ex_lockvar);
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn ex_debug(arguments: Option<&mut CommandArguments<'_>>) {
    run(arguments, debugger::ex_debug);
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn ex_debuggreedy(arguments: Option<&mut CommandArguments<'_>>) {
    run(arguments, debugger::ex_debuggreedy);
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn ex_breakadd(arguments: Option<&mut CommandArguments<'_>>) {
    run(arguments, debugger::ex_breakadd);
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn ex_breakdel(arguments: Option<&mut CommandArguments<'_>>) {
    run(arguments, debugger::ex_breakdel);
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn ex_breaklist(arguments: Option<&mut CommandArguments<'_>>) {
    run(arguments, debugger::ex_breaklist);
}
