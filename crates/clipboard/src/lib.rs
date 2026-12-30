//! The clipboard of the machine this process runs on, without an external program.
//!
//! [`Worker`] does all of it on a thread of its own, in the order asked for: a clipboard can block as long as the
//! program that owns its content likes. [`route`] says whether this machine's clipboard is the one that the user
//! looks at, or whether that one is behind the terminal.
#![forbid(unsafe_code)]

mod files;
mod route;
mod worker;

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod system;
#[cfg(any(target_os = "linux", windows))]
#[path = "arboard.rs"]
mod system;
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
#[path = "none.rs"]
mod system;

pub use route::{Route, Terminal, UNKNOWN_IS_SURE_OF, route};
#[cfg(target_os = "linux")]
pub use system::hold_if_asked;
pub use worker::Worker;

/// X11 and Wayland have two clipboards. Elsewhere both are the same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    /// `"+`: what ^C and ^V of other programs use.
    Clipboard,
    /// `"*`: what the mouse selected last.
    Primary,
}

/// Sentinel stamps for lock-free change detection on [`Worker`].
pub(crate) const UNSET_STAMP: u64 = 0;
pub(crate) const EMPTY_STAMP: u64 = 1;
pub(crate) const ASYNC_INIT_STAMP: u64 = 2;

/// Maps any counter or metadata hash outside the sentinel values (`0..=2`).
pub(crate) const fn encode_stamp(raw: u64) -> u64 {
    raw | (1u64 << 63)
}

/// Metadata-only snapshot of the system clipboard: `(stamp, has_text)`. Never reads clipboard text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Look {
    pub(crate) stamp: u64,
    pub(crate) has_text: bool,
}

/// A place that keeps text for other programs.
trait Clipboard {
    fn write(&mut self, selection: Selection, text: &str) -> Result<(), String>;
    /// `None` when there is something else than text, or nothing.
    fn read(&mut self, selection: Selection) -> Result<Option<String>, String>;
    /// Metadata-only snapshot (`changeCount` + types / `seq_num` + format / file metadata), never reading text.
    fn look(&mut self) -> Option<Look> {
        None
    }
    /// Checks whether the clipboard changed externally on backends without a fast main-thread look
    /// (X11/Wayland holder process and X11 selection owner, never reading text).
    fn poll_changed(&mut self) -> bool {
        false
    }
    /// Records baseline state at startup without reading clipboard text; returns whether clipboard
    /// appears to hold text (types/format/owner/file metadata).
    fn startup_has_text(&mut self) -> bool {
        self.look().is_some_and(|look| look.has_text)
    }
}

/// Tests name a directory in this variable, which then takes the place of the clipboard of the system. It is
/// what keeps the clipboard of whoever runs them out of it.
const FAKE: &str = "__RVIM_TEST_CLIPBOARD";

/// The clipboard for a [`Worker`].
fn open() -> Box<dyn Clipboard> {
    match std::env::var_os(FAKE) {
        Some(directory) => Box::new(files::Files::new(directory.into())),
        None => Box::new(system::System::default()),
    }
}

/// Non-blocking metadata-only look (`try_lock` on macOS) checked on the screen's main thread after
/// startup has initialized the baseline. Returns `None` if unsupported or contended.
pub(crate) fn try_fast_look() -> Option<Look> {
    match std::env::var_os(FAKE) {
        Some(directory) => Some(files::look_in(std::path::Path::new(&directory))),
        None => system::try_fast_look(),
    }
}

/// Whether this backend supports a fast main-thread look (macOS, Windows, test folder) vs worker-only (Linux).
pub(crate) fn has_fast_look() -> bool {
    std::env::var_os(FAKE).is_some() || system::has_fast_look()
}

/// Whether the test-folder backend is active.
pub(crate) fn is_test_clipboard() -> bool {
    std::env::var_os(FAKE).is_some()
}

/// Whether [`open`] gives a clipboard at all.
fn there_is_one() -> bool {
    std::env::var_os(FAKE).is_some() || system::there_is_one()
}
