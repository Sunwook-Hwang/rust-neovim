//! X11, Wayland and Windows.
use crate::{Clipboard, Selection};
use arboard::Error;
#[cfg(target_os = "linux")]
use arboard::{GetExtLinux as _, LinuxClipboardKind, SetExtLinux as _};

#[derive(Default)]
pub(crate) struct System {
    /// The processes that hold what was copied before, until they notice that it is not wanted any more.
    #[cfg(target_os = "linux")]
    holders: Vec<std::process::Child>,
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
}

/// There is one for each display server.
#[cfg(target_os = "linux")]
pub(crate) fn there_is_one() -> bool {
    ["WAYLAND_DISPLAY", "DISPLAY"]
        .into_iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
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
        self.holders.push(holder);
        Ok(())
    }

    fn read(&mut self, selection: Selection) -> Result<Option<String>, String> {
        text_or_nothing(opened()?.get().clipboard(kind(selection)).text())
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
