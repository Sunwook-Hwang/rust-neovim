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
    /// allocated for `'a`.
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

    fn text_at(&self, text: *const u8) -> &[u8] {
        if text.is_null() {
            return &[];
        }
        // SAFETY: Both constructors require `arg` and `cmd` to be NUL-terminated for `'a`, and every
        // method that changes them stays at or before that NUL.
        unsafe { CStr::from_ptr(text.cast()) }.to_bytes()
    }

    /// Puts `text` in place of the argument and returns the old argument pointer.
    ///
    /// # Safety
    /// `text` is null or writable NUL-terminated text that stays allocated until the argument is
    /// replaced again or this borrow ends.
    pub unsafe fn replace_arg(&mut self, text: *mut u8) -> *mut u8 {
        core::mem::replace(&mut self.raw.arg, text)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn exarg() -> Exarg {
        Exarg {
            arg: ptr::null_mut(),
            args: ptr::null_mut(),
            arglens: ptr::null_mut(),
            argc: 0,
            nextcmd: ptr::null_mut(),
            cmd: ptr::null_mut(),
            cmdlinep: ptr::null_mut(),
            cmdline_tofree: ptr::null_mut(),
            cmdidx: 0,
            argt: 0,
            skip: 0,
            forceit: 0,
            addr_count: 0,
            line1: 0,
            line2: 0,
            addr_type: 0,
            flags: 0,
            do_ecmd_cmd: ptr::null_mut(),
            do_ecmd_lnum: 0,
            append: 0,
            usefilter: 0,
            amount: 0,
            regname: 0,
            force_bin: 0,
            read_edit: 0,
            mkdir_p: 0,
            force_ff: 0,
            force_enc: 0,
            bad_char: 0,
            useridx: 0,
            errmsg: ptr::null_mut(),
            ea_getline: ptr::null(),
            cookie: ptr::null_mut(),
            cstack: ptr::null_mut(),
        }
    }

    #[test]
    fn text_is_empty_without_an_argument_and_a_line_needs_a_nul() {
        let mut raw = exarg();
        assert!(ExCommand::with_line(&mut raw, &mut b"tabn".to_vec(), 4).is_none());
        assert!(ExCommand::with_line(&mut raw, &mut b"tabn\0".to_vec(), 6).is_none());
        let mut line = *b"tabn\0";
        let command = ExCommand::with_line(&mut raw, &mut line, 4).unwrap();
        assert_eq!((command.cmd(), command.arg()), (&b"tabn"[..], &b""[..]));
    }

    #[test]
    fn splitting_the_argument_ends_it_and_locates_the_next_command() {
        let mut raw = exarg();
        let mut line = *b"isearch 2/pat/|echo\0";
        let mut command = ExCommand::with_line(&mut raw, &mut line, 8).unwrap();
        command.advance_arg(2);
        assert_eq!(command.arg(), b"pat/|echo");
        assert_eq!(command.split_arg_at(3), b"|echo");
        assert_eq!(
            (command.arg(), command.cmd()),
            (&b"pat"[..], &b"isearch 2/pat"[..])
        );
        command.set_next_after_split(Some(1));
        let next = command.nextcmd as usize - command.cmd as usize;
        command.set_next_in_arg(None);
        assert!(command.nextcmd.is_null());
        assert_eq!(line[next..], *b"echo\0");
    }

    #[test]
    #[should_panic(expected = "count <= self.arg().len()")]
    fn advancing_past_the_argument_panics() {
        let mut raw = exarg();
        let mut line = *b"a\0b\0";
        ExCommand::with_line(&mut raw, &mut line, 0)
            .unwrap()
            .advance_arg(2);
    }
}
