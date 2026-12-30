//! X11, Wayland and Windows.
#[cfg(windows)]
use crate::encode_stamp;
use crate::{Clipboard, Look, Selection};
use arboard::Error;
#[cfg(target_os = "linux")]
use arboard::{GetExtLinux as _, LinuxClipboardKind, SetExtLinux as _};

#[cfg(target_os = "linux")]
struct X11Owner {
    conn: x11rb::rust_connection::RustConnection,
    clipboard: u32,
    last_owner: Option<u32>,
}

#[cfg(target_os = "linux")]
impl X11Owner {
    fn open() -> Option<Self> {
        use x11rb::protocol::xproto::ConnectionExt as _;
        let display = std::env::var_os("DISPLAY")?;
        if display.is_empty() {
            return None;
        }
        let (conn, _) = x11rb::connect(None).ok()?;
        let clipboard = conn
            .intern_atom(false, b"CLIPBOARD")
            .ok()?
            .reply()
            .ok()?
            .atom;
        Some(Self {
            conn,
            clipboard,
            last_owner: None,
        })
    }

    fn current_owner(&self) -> Option<u32> {
        use x11rb::protocol::xproto::ConnectionExt as _;
        let owner = self
            .conn
            .get_selection_owner(self.clipboard)
            .ok()?
            .reply()
            .ok()?
            .owner;
        (owner != 0).then_some(owner)
    }

    fn refresh(&mut self) {
        self.last_owner = self.current_owner();
    }

    fn poll_changed(&mut self) -> bool {
        let now = self.current_owner();
        let changed = now.is_some() && now != self.last_owner;
        self.last_owner = now;
        changed
    }
}

#[derive(Default)]
pub(crate) struct System {
    /// Our current holder for `Selection::Clipboard`; when it exits, another program took ownership.
    #[cfg(target_os = "linux")]
    clipboard_holder: Option<std::process::Child>,
    /// The processes that hold what was copied before, until they notice that it is not wanted any more.
    #[cfg(target_os = "linux")]
    holders: Vec<std::process::Child>,
    /// Lazy X11 connection to observe `CLIPBOARD` selection owner when no holder of ours is active.
    #[cfg(target_os = "linux")]
    x11: Option<X11Owner>,
}

fn opened() -> Result<arboard::Clipboard, String> {
    arboard::Clipboard::new().map_err(|error| error.to_string())
}

fn text_or_nothing(text: Result<String, Error>) -> Result<Option<String>, String> {
    match text {
        Ok(text) => Ok(Some(text)),
        Err(Error::ContentNotAvailable) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(windows)]
pub(crate) fn there_is_one() -> bool {
    true
}

#[cfg(windows)]
pub(crate) fn has_fast_look() -> bool {
    true
}

#[cfg(windows)]
pub(crate) fn try_fast_look() -> Option<Look> {
    let seq = clipboard_win::raw::seq_num().map_or(0, |n| u64::from(n.get()));
    let has_text = clipboard_win::raw::is_format_avail(clipboard_win::formats::CF_UNICODETEXT);
    Some(Look {
        stamp: encode_stamp(seq),
        has_text,
    })
}

/// Windows ends its lines with a carriage return too. It has one clipboard for both selections.
#[cfg(windows)]
impl Clipboard for System {
    fn write(&mut self, _: Selection, text: &str) -> Result<(), String> {
        let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
        opened()?.set_text(text).map_err(|error| error.to_string())
    }

    fn read(&mut self, _: Selection) -> Result<Option<String>, String> {
        let text = text_or_nothing(opened()?.get_text())?;
        Ok(text.map(|text| text.replace("\r\n", "\n")))
    }

    fn look(&mut self) -> Option<Look> {
        try_fast_look()
    }
}

/// There is one for each display server.
#[cfg(target_os = "linux")]
pub(crate) fn there_is_one() -> bool {
    ["WAYLAND_DISPLAY", "DISPLAY"]
        .into_iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

#[cfg(target_os = "linux")]
pub(crate) fn has_fast_look() -> bool {
    false
}

#[cfg(target_os = "linux")]
pub(crate) fn try_fast_look() -> Option<Look> {
    None
}

/// Tells a process of this program that it is a holder, and for which selection.
#[cfg(target_os = "linux")]
const HOLDER: &str = "__RVIM_CLIPBOARD_HOLDER";

/// Here a program that copied gives the text to each one that pastes, and with its end the text is gone. So a
/// second process of this program holds it: the editor can end, and the text stays until something else is copied.
#[cfg(target_os = "linux")]
impl Clipboard for System {
    fn write(&mut self, selection: Selection, text: &str) -> Result<(), String> {
        use std::io::{Read as _, Write as _};
        use std::os::unix::process::CommandExt as _;
        use std::process::{Command, Stdio};
        let held = || -> std::io::Result<_> {
            let mut holder = Command::new(std::env::current_exe()?)
                .env(
                    HOLDER,
                    if selection == Selection::Primary {
                        "primary"
                    } else {
                        "clipboard"
                    },
                )
                .current_dir("/")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                // The end of the terminal does not reach it there.
                .process_group(0)
                .spawn()?;
            let sent = match holder.stdin.take() {
                Some(mut input) => input.write_all(text.as_bytes()),
                None => Ok(()),
            };
            let mut ready = [0];
            let answer = sent.and_then(|()| match &mut holder.stdout {
                Some(output) => output.read_exact(&mut ready),
                None => Ok(()),
            });
            Ok((holder, answer))
        };
        let (mut holder, answer) = held().map_err(|error| error.to_string())?;
        self.holders
            .retain_mut(|holder| matches!(holder.try_wait(), Ok(None)));
        if answer.is_err() {
            let _ = holder.wait();
            return Err("the display server cannot be reached".into());
        }
        if selection == Selection::Clipboard {
            if let Some(old) = self.clipboard_holder.replace(holder) {
                self.holders.push(old);
            }
            if let Some(x11) = self.x11.as_mut() {
                x11.refresh();
            }
        } else {
            self.holders.push(holder);
        }
        Ok(())
    }

    fn read(&mut self, selection: Selection) -> Result<Option<String>, String> {
        text_or_nothing(opened()?.get().clipboard(kind(selection)).text())
    }

    fn poll_changed(&mut self) -> bool {
        if let Some(holder) = self.clipboard_holder.as_mut() {
            match holder.try_wait() {
                Ok(None) => return false,
                Ok(Some(_)) | Err(_) => {
                    self.clipboard_holder = None;
                    if let Some(x11) = self.x11.as_mut() {
                        x11.refresh();
                    }
                    return true;
                }
            }
        }
        if self.x11.is_none() {
            self.x11 = X11Owner::open();
        }
        self.x11.as_mut().is_some_and(X11Owner::poll_changed)
    }

    fn startup_has_text(&mut self) -> bool {
        if self.x11.is_none() {
            self.x11 = X11Owner::open();
        }
        if let Some(x11) = self.x11.as_mut() {
            x11.refresh();
            return x11.last_owner.is_some();
        }
        false
    }
}

#[cfg(target_os = "linux")]
fn kind(selection: Selection) -> LinuxClipboardKind {
    match selection {
        Selection::Clipboard => LinuxClipboardKind::Clipboard,
        Selection::Primary => LinuxClipboardKind::Primary,
    }
}

/// The whole life of a holder, before anything else of the program starts. Returns at once in every other process.
#[cfg(target_os = "linux")]
pub fn hold_if_asked() {
    use std::io::{Read as _, Write as _};
    let Some(selection) = std::env::var_os(HOLDER) else {
        return;
    };
    let selection = if selection == "primary" {
        Selection::Primary
    } else {
        Selection::Clipboard
    };
    let mut text = String::new();
    let held = std::io::stdin().read_to_string(&mut text).is_ok()
        && opened().is_ok_and(|mut clipboard| {
            let mut output = std::io::stdout();
            // The other side can be gone already; the text is held for others.
            let _ = output.write_all(b"1").and_then(|()| output.flush());
            clipboard
                .set()
                .clipboard(kind(selection))
                .wait()
                .text(text)
                .is_ok()
        });
    std::process::exit(i32::from(!held));
}
