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

/// A place that keeps text for other programs.
trait Clipboard {
    fn write(&mut self, selection: Selection, text: &str) -> Result<(), String>;
    /// `None` when there is something else than text, or nothing.
    fn read(&mut self, selection: Selection) -> Result<Option<String>, String>;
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

/// Whether [`open`] gives a clipboard at all.
fn there_is_one() -> bool {
    std::env::var_os(FAKE).is_some() || system::there_is_one()
}
