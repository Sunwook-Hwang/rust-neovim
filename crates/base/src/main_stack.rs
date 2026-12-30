//! The main thread's stack, on which nested Vim script, Ex commands and Lua recurse.
//!
//! Nvim ends a recursion by counting (E1169 after 1000 operands, E132 after 'maxfuncdepth' calls,
//! E169 after 200 command lines) and runs out of stack first when 'maxfuncdepth' is raised. Here
//! the stack is large enough for every counted limit, and [`is_exhausted`] ends what no count does.

use crate::libc_ext::{self, Limit};
use core::cell::Cell;
use core::hint::black_box;
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::OnceLock;

/// The size `rvi`'s build script links on macOS, and the soft limit wanted elsewhere.
const WANTED: u64 = 64 << 20;
/// Kept free for what runs below the innermost check: an error message, a redraw, a regexp.
const RESERVE: usize = 2 << 20;
/// More than Linux maps below the stack pointer of a new program (128 KB).
const PROBE: u64 = 1 << 20;
const RLIMIT_STACK: i32 = 3;

/// The lowest address a nested evaluation may start at; 0 until [`begin`].
static FLOOR: AtomicUsize = AtomicUsize::new(0);
/// The limit this process was started with, once `begin` has raised it.
static INHERITED: OnceLock<Limit> = OnceLock::new();

thread_local! {
    static IS_MAIN: Cell<bool> = const { Cell::new(false) };
}

fn stack_pointer() -> usize {
    let mark = 0u8;
    core::ptr::from_ref(black_box(&mark)).addr()
}

fn limit() -> Option<Limit> {
    let mut limit = Limit { soft: 0, hard: 0 };
    (libc_ext::getrlimit(RLIMIT_STACK, &mut limit) == 0).then_some(limit)
}

fn set_limit(limit: Limit) -> bool {
    libc_ext::setrlimit(RLIMIT_STACK, &limit) == 0
}

/// The limit to run with when started with `inherited`.
fn raised(inherited: Limit) -> Limit {
    Limit {
        soft: inherited.soft.max(WANTED.min(inherited.hard)),
        ..inherited
    }
}

/// Linux grows the main stack on demand up to the soft limit of the moment.
fn grow() -> u64 {
    let Some(inherited) = limit() else {
        return 0;
    };
    let wanted = raised(inherited);
    if wanted == inherited {
        return inherited.soft;
    }
    if !set_limit(wanted) {
        return inherited.soft;
    }
    let _ = INHERITED.set(inherited);
    wanted.soft
}

/// How much of `size` a stack has that was mapped in one piece when the program started, `None` for
/// one that grows. Linux itself maps some pages below the stack pointer and adds more on demand; an
/// emulator (Rosetta, QEMU) maps the limit of the start, and a raised limit changes nothing there.
fn mapped_at_start(size: u64, is_mapped: impl Fn(u64) -> bool) -> Option<u64> {
    if !is_mapped(PROBE) {
        return None;
    }
    let mut size = size;
    while size > PROBE && !is_mapped(size) {
        size /= 2;
    }
    Some(size)
}

/// Whether every page of the `length` bytes below the stack pointer is mapped.
#[cfg(target_os = "linux")]
fn is_mapped_below(length: u64) -> bool {
    const PAGE: usize = 4096;
    let end = stack_pointer() & !(PAGE - 1);
    usize::try_from(length)
        .ok()
        .and_then(|length| Some((end.checked_sub(length)?, length)))
        .is_some_and(|(start, length)| {
            libc_ext::msync(start, length, libc_ext::SyncMode::Async) == 0
        })
}

#[cfg(not(target_os = "linux"))]
fn is_mapped_below(_: u64) -> bool {
    false
}

/// Call once, first thing in `main`.
pub fn begin() {
    IS_MAIN.set(true);
    let size = if cfg!(target_os = "macos") {
        WANTED
    } else if cfg!(target_os = "linux") {
        let size = grow().min(WANTED);
        mapped_at_start(size, is_mapped_below).unwrap_or(size)
    } else {
        return;
    };
    let usable = usize::try_from(size).unwrap_or(0).saturating_sub(RESERVE);
    if usable != 0 {
        FLOOR.store(stack_pointer().saturating_sub(usable), Relaxed);
    }
}

/// The address down to which the stack may be used, `None` on other threads than the main one.
pub fn floor() -> Option<usize> {
    let floor = FLOOR.load(Relaxed);
    (IS_MAIN.get() && floor != 0).then_some(floor)
}

/// Whether the main thread is too close to the end of its stack to evaluate anything nested.
#[inline]
pub fn is_exhausted() -> bool {
    stack_pointer() < FLOOR.load(Relaxed)
}

/// Gives this process the stack limit it was started with again: a child must not see ours.
pub fn restore_limit() {
    if let Some(&inherited) = INHERITED.get() {
        set_limit(inherited);
    }
}

/// Runs `spawn`, whose child process inherits the limit this process was started with.
pub fn spawning<R>(spawn: impl FnOnce() -> R) -> R {
    restore_limit();
    let result = spawn();
    if let Some(&inherited) = INHERITED.get() {
        set_limit(raised(inherited));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raises_the_soft_limit_up_to_the_hard_one_only() {
        let raise = |soft, hard| raised(Limit { soft, hard }).soft;
        assert_eq!(raise(8 << 20, u64::MAX), WANTED);
        assert_eq!(raise(8 << 20, 16 << 20), 16 << 20);
        assert_eq!(raise(u64::MAX, u64::MAX), u64::MAX);
        assert_eq!(raise(128 << 20, 256 << 20), 128 << 20);
    }

    #[test]
    fn a_stack_mapped_at_the_start_has_its_own_size() {
        let mapped = |bytes: u64| move |length: u64| length <= bytes;
        assert_eq!(mapped_at_start(WANTED, mapped(128 << 10)), None);
        assert_eq!(mapped_at_start(WANTED, mapped(8 << 20)), Some(8 << 20));
        assert_eq!(mapped_at_start(WANTED, mapped(7 << 20)), Some(4 << 20));
        assert_eq!(mapped_at_start(WANTED, mapped(WANTED)), Some(WANTED));
        assert_eq!(mapped_at_start(8 << 20, mapped(WANTED)), Some(8 << 20));
    }

    #[test]
    fn the_limit_reads_back_as_set() {
        let now = limit().expect("getrlimit");
        assert!(now.soft != 0 && now.soft <= now.hard);
        assert!(set_limit(now));
        assert_eq!(limit(), Some(now));
    }

    #[test]
    fn unknown_stack_is_never_exhausted() {
        assert!(!is_exhausted());
        assert_eq!(spawning(|| 7), 7);
    }
}
