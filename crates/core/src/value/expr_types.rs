//! Expression-evaluator data types that lower layers (state) read or build.
//! The evaluator itself is in `reovim_expr::value::expression`.
#![allow(non_upper_case_globals)]
use crate::value::conditionals::ConditionalStack;
use crate::value::exception::Exception;
use crate::value::function::PartialFunction;
use crate::value::*;
use core::cell::{Cell, RefCell};
use core::ffi::CStr;
use reovim_base::line_source::LineSource;
use std::ffi::CString;
use std::rc::Rc;

/// The error, interrupt or exception that waits while a `:finally` clause runs.
pub struct PendingTry {
    pub errors: i32,
    pub interrupted: bool,
    pub thrown: bool,
    pub exception: Option<Rc<Exception>>,
}

/// What the command crate keeps for a compiled function body while it runs: the shell that `do_cmdline`
/// is around a body that is read line by line. Drop it after `end`.
pub trait BodyShell {
    /// Before one statement.
    fn run_pre(&mut self);
    /// After the statement of the command `name`: whether the body must stop or unwind to `:finally`.
    fn run_post(&mut self, name: &CStr) -> bool;
    /// `:try`.
    fn enter_try(&mut self);
    /// `:finally`: the error, interrupt or exception that waits until the clause is done.
    fn enter_finally(&mut self) -> Box<PendingTry>;
    /// Leaves a `:try` region, with what `enter_finally` gave: whether the body must stop.
    fn leave_try(&mut self, pending: Option<Box<PendingTry>>, resume: bool) -> bool;
    /// Goes on with the command loop behind the statement that just ran, up to the end of the body, and
    /// ends it. `stack` has the conditionals that are open there, `kept` the numbers and the texts of the
    /// lines from the outermost loop on, and `source` gives the lines that follow.
    fn go_on_with_lines(
        &mut self,
        source: &dyn LineSource,
        stack: ConditionalStack,
        kept: &[(i32, &CStr)],
    );
    /// The end of the body.
    fn end(&mut self);
}

impl dyn BodyShell {
    /// Runs `statement`, which stands for the command `name`: whether the body must stop or unwind.
    #[inline]
    pub fn run(&mut self, name: &CStr, statement: impl FnOnce()) -> bool {
        self.run_pre();
        statement();
        self.run_post(name)
    }
}

/// How an expression is read. A command is complete when its expression is: nothing asks for more
/// lines.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EvalArg {
    /// 1: evaluate it, 0: only parse it.
    pub flags: i32,
}

impl EvalArg {
    pub const fn parsing() -> Self {
        Self { flags: 0 }
    }

    /// For the expression of a command, which is only parsed when the command is skipped.
    pub const fn for_command(skip: bool) -> Self {
        Self {
            flags: !skip as i32,
        }
    }
}

/// How a function is called, besides its name and its arguments. What a call needs stays while the
/// function runs, which can delete the variable that this was read from.
pub struct FuncExec<'a> {
    /// Fills the last argument, for a user function that has a place for it. Any other user function is
    /// called without that argument.
    pub last_argument: Option<fn(&mut Value)>,
    pub firstline: i32,
    pub lastline: i32,
    /// The call sets this: whether the function takes a range of lines itself.
    pub takes_range: bool,
    pub evaluate: bool,
    pub partial: Option<shared::OwnedPartial>,
    pub selfdict: Option<shared::OwnedDict>,
    /// The receiver of a `->` method call. It is the first argument while the call runs, and the
    /// caller, who clears it, has it back after that.
    pub base: Option<&'a mut Value>,
    pub found_var: bool,
}

impl FuncExec<'_> {
    pub const fn evaluated() -> Self {
        Self {
            last_argument: None,
            firstline: 0,
            lastline: 0,
            takes_range: false,
            evaluate: true,
            partial: None,
            selfdict: None,
            base: None,
            found_var: false,
        }
    }

    /// A call from the line of the cursor.
    pub fn at_line(line: i32) -> Self {
        Self {
            firstline: line,
            lastline: line,
            ..Self::evaluated()
        }
    }
}

/// A function with the arguments and the dictionary that a call of it gets.
pub struct Partial {
    pub copy_id: Cell<i32>,
    pub function: PartialFunction,
    /// The dictionary was bound when the function was read from it, not by the script.
    pub auto: bool,
    /// What a call has before its own arguments.
    pub args: Vec<Value>,
    pub dict: Option<shared::OwnedDict>,
}

impl Partial {
    /// A partial that binds nothing yet. It gets its arguments and its dictionary before it is shared.
    pub const fn of(function: PartialFunction) -> Self {
        Self {
            copy_id: Cell::new(0),
            function,
            auto: false,
            args: Vec::new(),
            dict: None,
        }
    }

    /// Whether the function has an empty name, as only the one of `v:lua` has.
    #[inline]
    pub fn is_nameless(&self) -> bool {
        matches!(&self.function, PartialFunction::Named(name) if name.text().is_empty())
    }

    /// The name of the function that this calls.
    pub fn name(&self) -> &CStr {
        match &self.function {
            PartialFunction::Named(name) => name.as_cstr(),
            PartialFunction::Bound(function) => function.name(),
        }
    }
}

impl From<Partial> for shared::OwnedPartial {
    #[inline]
    fn from(partial: Partial) -> Self {
        Self::of(partial)
    }
}

impl From<Partial> for Value {
    #[inline]
    fn from(partial: Partial) -> Self {
        shared::OwnedPartial::from(partial).into()
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        self.args.clear();
        self.dict = None;
    }
}

#[derive(Clone, Copy, Default)]
pub struct LineProfile {
    pub count: i32,
    pub total: u64,
    /// The time without that of the functions called from the line.
    pub own: u64,
}

/// What the profiler counted for a function.
pub struct FunctionProfile {
    pub profiling: i32,
    pub profile_initialized: i32,
    pub time_count: i32,
    pub time_total: u64,
    pub time_self: u64,
    pub time_children: u64,
    /// Empty in a function that the profiler does not follow.
    pub line_profile: Vec<LineProfile>,
    pub line_start: u64,
    pub line_children: u64,
    pub line_wait: u64,
    pub line_index: i32,
    pub line_executed: i32,
}

impl FunctionProfile {
    pub const NONE: Self = Self {
        profiling: 0,
        profile_initialized: 0,
        time_count: 0,
        time_total: 0,
        time_self: 0,
        time_children: 0,
        line_profile: Vec::new(),
        line_start: 0,
        line_children: 0,
        line_wait: 0,
        line_index: 0,
        line_executed: 0,
    };
}

/// A user function. What `:function` read stays as it is: a new definition is a new record.
pub struct Function {
    pub varargs: bool,
    pub flags: Cell<i32>,
    pub calls: Cell<i32>,
    pub cleared: Cell<bool>,
    pub args: Vec<CString>,
    /// The expressions of the last arguments, which a call can leave out.
    pub defaults: Vec<CString>,
    /// The body. A line that took in the ones that continue it has a `None` for each of them.
    pub lines: Vec<Option<CString>>,
    pub lua_ref: Cell<i32>,
    pub profile: RefCell<FunctionProfile>,
    pub script: crate::value::abi_types::ScriptContext,
    /// Number of string-name references (`func_ref`) currently held for a counted function.
    pub(super) name_refs: Cell<usize>,
    /// The call in which a closure was made.
    pub scoped: RefCell<Option<CallRef>>,
    pub name: CString,
    /// The name for the user, where `<SNR>` stands for the special byte of `name`.
    pub expanded_name: Option<CString>,
    /// Whether the table of functions has this one. Only [`super::function`] changes it.
    pub(super) listed: Cell<bool>,
}

/// How many variables of a call can be in [`Call::slots`].
pub const CALL_SLOTS: usize = 16;

/// The frame of a call. The closures that were made in it keep it when the call is over.
pub struct Call {
    pub function: Option<super::function::FunctionRef>,
    /// `l:`, `a:` and `a:000`. While the function runs the values in `a:` and `a:000` belong to the
    /// caller, and the item `a:000` counts no reference to the list.
    pub locals: OwnedDict,
    pub args: OwnedDict,
    pub varargs: OwnedList,
    /// The local variables of a compiled body.
    pub slots: [Cell<Value>; CALL_SLOTS],
    /// What `:return` gives.
    pub result: RefCell<Value>,
    pub state: reovim_base::line_source::BodyState,
    pub defer: RefCell<Vec<Deferred>>,
    pub profile_child: Cell<u64>,
    /// The call that this one goes back to; `None` when it is over.
    pub caller: RefCell<Option<CallRef>>,
    pub copy_id: Cell<i32>,
    /// The places in `args` of the variables that every call has. They are there already when a frame
    /// is used again.
    pub fixed: Cell<Option<[usize; 4]>>,
}

/// A counted reference to the frame of a call.
pub type CallRef = std::rc::Rc<Call>;

/// What `:defer` runs at the end of a call.
pub struct Deferred {
    pub name: CString,
    /// The first `count` are set; a builtin function writes an end mark behind them.
    pub args: [Value; 21],
    pub count: usize,
}

pub const FC_NATIVE_REF: i32 = 0x2000;

impl Function {
    pub fn script_ref(&self) -> Option<(crate::script::ScriptEngine, i32)> {
        use crate::script::ScriptEngine;
        (self.flags.get() & FC_NATIVE_REF != 0).then(|| (ScriptEngine::Native, self.lua_ref.get()))
    }
}
