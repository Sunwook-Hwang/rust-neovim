//! The Ex command a handler runs for: `exarg_T` behind a borrow, with its text as slices.
pub use crate::value::abi_types::Exarg;
use core::{ffi::CStr, marker::PhantomData, ops::Deref, ptr};

/// One Ex command being executed.
///
/// The scalar fields and raw text pointers of the C record are readable through `Deref`. There is
/// no `DerefMut`: `arg` and `cmd` can only move along the text they already point to, so the slices
/// from [`ExCommand::arg`] and [`ExCommand::cmd`] stay inside a NUL-terminated line.
pub struct ExCommand<'a> {
    raw: &'a mut Exarg,
    text: PhantomData<&'a mut [u8]>,
}

impl Deref for ExCommand<'_> {
    type Target = Exarg;

    fn deref(&self) -> &Exarg {
        self.raw
    }
}

impl<'a> ExCommand<'a> {
    /// Borrows the record that `do_one_cmd` hands to a command handler.
    ///
    /// # Safety
    /// While the result lives, `raw` is accessed only through it and [`ExCommand::as_mut_ptr`].
    /// Its `arg` and `cmd` are each null or point into writable NUL-terminated text that stays
    /// allocated for `'a`. Its `cmdlinep` is null, or points to null or to the start of the line
    /// that holds `cmd`.
    pub unsafe fn new(raw: &'a mut Exarg) -> Self {
        Self {
            raw,
            text: PhantomData,
        }
    }

    /// Points `raw` at the command text `line`, whose argument starts at byte `arg_at`.
    /// Returns `None` when no NUL ends the argument.
    pub fn with_line(raw: &'a mut Exarg, line: &'a mut [u8], arg_at: usize) -> Option<Self> {
        line.get(arg_at..)?.contains(&0).then(|| {
            raw.cmd = line.as_mut_ptr();
            raw.arg = raw.cmd.wrapping_add(arg_at);
            raw.nextcmd = ptr::null_mut();
            raw.cmdlinep = ptr::null_mut();
            Self {
                raw,
                text: PhantomData,
            }
        })
    }

    /// The record for a callee that still takes `exarg_T *`.
    pub fn as_mut_ptr(&mut self) -> *mut Exarg {
        self.raw
    }

    /// The argument text after the command name; empty when there is none.
    pub fn arg(&self) -> &[u8] {
        self.text_at(self.raw.arg)
    }

    /// The command line from the command name on; empty when there is none.
    pub fn cmd(&self) -> &[u8] {
        self.text_at(self.raw.cmd)
    }

    /// The part of the command line before the command name: its range and modifiers. `None` when
    /// the command starts the line.
    pub fn text_before_cmd(&self) -> Option<&[u8]> {
        // SAFETY: `ExCommand::new` requires `cmdlinep` to be null or readable.
        let line = unsafe { self.raw.cmdlinep.as_ref() }.copied()?;
        let len = (self.raw.cmd as usize).checked_sub(line as usize)?;
        self.text_at(line)
            .get(..len)
            .filter(|text| !text.is_empty())
    }

    fn text_at(&self, text: *const u8) -> &[u8] {
        if text.is_null() {
            return &[];
        }
        // SAFETY: Both constructors require `arg` and `cmd` to be NUL-terminated for `'a`, and every
        // method that changes them stays at or before that NUL.
        unsafe { CStr::from_ptr(text.cast()) }.to_bytes()
    }

    /// Runs `run` with `text`, which ends in a NUL, in place of the argument.
    ///
    /// # Panics
    /// When `text` holds no NUL.
    pub fn with_arg<R>(&mut self, text: &mut [u8], run: impl FnOnce(&mut Self) -> R) -> R {
        assert!(text.contains(&0));
        let typed = core::mem::replace(&mut self.raw.arg, text.as_mut_ptr());
        let result = run(self);
        self.raw.arg = typed;
        result
    }

    /// Drops the first `count` bytes of the argument.
    ///
    /// # Panics
    /// When the argument is shorter than `count`.
    pub fn advance_arg(&mut self, count: usize) {
        assert!(count <= self.arg().len());
        self.raw.arg = self.raw.arg.wrapping_add(count);
    }

    /// Ends the argument before byte `at` and returns the text that followed that byte.
    ///
    /// # Panics
    /// When the argument has no byte `at`.
    pub fn split_arg_at(&mut self, at: usize) -> &[u8] {
        assert!(at < self.arg().len());
        let cut = self.raw.arg.wrapping_add(at);
        // SAFETY: `at` is before the terminating NUL of the writable argument text.
        unsafe { cut.write(0) };
        self.text_at(cut.wrapping_add(1))
    }

    /// Continues with the command `offset` bytes into the text [`ExCommand::split_arg_at`]
    /// returned, or with none.
    pub fn set_next_after_split(&mut self, offset: Option<usize>) {
        let tail = self.raw.arg.wrapping_add(self.arg().len() + 1);
        self.raw.nextcmd = offset.map_or(ptr::null_mut(), |offset| tail.wrapping_add(offset));
    }

    /// Continues with the command `offset` bytes into the argument, or with none.
    pub fn set_next_in_arg(&mut self, offset: Option<usize>) {
        self.raw.nextcmd = offset.map_or(ptr::null_mut(), |offset| {
            assert!(offset <= self.arg().len());
            self.raw.arg.wrapping_add(offset)
        });
    }

    /// Reports `message` when the handler returns.
    pub fn set_error(&mut self, message: &'static CStr) {
        self.raw.errmsg = message.as_ptr().cast_mut().cast();
    }

    /// Reports the text a callee returned, or nothing for null.
    pub fn set_error_ptr(&mut self, message: *mut u8) {
        self.raw.errmsg = message;
    }

    pub fn set_line1(&mut self, line: i32) {
        self.raw.line1 = line;
    }

    pub fn set_line2(&mut self, line: i32) {
        self.raw.line2 = line;
    }

    pub fn set_forceit(&mut self, forceit: i32) {
        self.raw.forceit = forceit;
    }

    pub fn set_cmdidx(&mut self, cmdidx: i32) {
        self.raw.cmdidx = cmdidx;
    }
}

/// Exports the command-table entry `$name`, which runs the handler `$target`.
#[macro_export]
macro_rules! ex_cmd {
    ($name:ident, $target:path) => {
        /// # Safety
        /// `eap` is the `exarg_T` of the command being executed: nothing else accesses it during
        /// the call, and its `arg` and `cmd` are null or writable NUL-terminated text.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name(eap: &mut $crate::ex_command::Exarg) {
            // SAFETY: The caller contract is the one of `ExCommand::new`.
            $target(&mut unsafe { $crate::ex_command::ExCommand::new(eap) });
        }
    };
}
