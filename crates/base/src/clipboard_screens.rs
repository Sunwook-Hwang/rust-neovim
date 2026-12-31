//! Which attached screen the clipboard belongs to: the one where a key was pressed last.
//!
//! A screen takes part when it asked for the option `rvim_clipboard`. It then gets what is copied, reads its
//! clipboard when it is asked to, and answers with `nvim_ui_term_event("clipboard", …)`. The editor itself never
//! touches a clipboard and does not know what a screen does with the text.
//!
//! This is the state that the crates below the screens need to know. It belongs to the main thread.
#![forbid(unsafe_code)]

use std::cell::{Cell, RefCell};

/// The clipboard of `"+` and the one of `"*`. Many systems have one for both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Clipboard,
    Primary,
}

impl Selection {
    /// The selection of a register name, as `"+`.
    pub fn of_register(name: i32) -> Option<Self> {
        match u8::try_from(name) {
            Ok(b'+') => Some(Self::Clipboard),
            Ok(b'*') => Some(Self::Primary),
            _ => None,
        }
    }

    /// The name in the events of a screen.
    pub fn name(self) -> &'static str {
        match self {
            Self::Clipboard => "clipboard",
            Self::Primary => "primary",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// What a screen is told.
pub enum Event<'a> {
    /// Keep `text` for other programs. `regtype` is what `getregtype()` calls it: `v`, `V` or a block.
    Set {
        selection: Selection,
        text: &'a [u8],
        regtype: &'a [u8],
    },
    /// Say what is there, with this number in the answer. Unless the user `named` the register (`"+`), only when
    /// that asks nobody: the editor puts its own text otherwise.
    Get {
        selection: Selection,
        request: i64,
        named: bool,
    },
}

/// The answer to [`Event::Get`]. No text when the screen cannot tell, for the reason it may give.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    pub request: i64,
    pub text: Option<Vec<u8>>,
    pub reason: Option<Vec<u8>>,
}

/// Whether an OSC of the terminal was the answer to a question of the screen.
pub type TerminalReply = fn(&[u8]) -> bool;

/// Sends an event to the screen of a channel.
pub type Sender = fn(u64, &Event<'_>);

/// Callback invoked by the terminal input stream before sending keys or on focus gain.
pub type Hook = fn();

struct Screen {
    channel: u64,
    /// How to tell it something, when it wants to be told.
    sender: Option<Sender>,
    /// Whether this screen reported a clipboard change newer than the editor's last unnamed write.
    outside_newer: bool,
}

#[derive(Default)]
struct Screens {
    attached: Vec<Screen>,
    /// Where the last key came from.
    typed: u64,
}

impl Screens {
    fn find(&mut self, channel: u64) -> Option<&mut Screen> {
        self.attached
            .iter_mut()
            .find(|screen| screen.channel == channel)
    }

    /// The screen where a key was pressed last, or the oldest one when that one is gone.
    fn current(&self) -> Option<&Screen> {
        let typed = |screen: &&Screen| screen.channel == self.typed;
        self.attached
            .iter()
            .find(typed)
            .or_else(|| self.attached.first())
    }
}

thread_local! {
    static SCREENS: RefCell<Screens> = RefCell::default();
    static ALLOWED: Cell<bool> = const { Cell::new(false) };
    static ANSWER: RefCell<Option<Answer>> = const { RefCell::new(None) };
    static TERMINAL_REPLY: Cell<Option<TerminalReply>> = const { Cell::new(None) };
    static BEFORE_KEY: Cell<Option<Hook>> = const { Cell::new(None) };
    static FOCUS_GAINED: Cell<Option<Hook>> = const { Cell::new(None) };
    static COPIED_TO: Cell<Option<u64>> = const { Cell::new(None) };
    static WRITTEN: [Cell<u32>; 2] = const { [Cell::new(0), Cell::new(0)] };
}

/// Says that this editor uses the clipboards of its screens. One started with `--clean` or `-u NONE` does not:
/// it is like nvim.
pub fn allow() {
    ALLOWED.set(true);
}

pub fn attached(channel: u64) {
    SCREENS.with_borrow_mut(|screens| {
        if screens.find(channel).is_none() {
            screens.attached.push(Screen {
                channel,
                sender: None,
                outside_newer: false,
            });
        }
    });
}

pub fn detached(channel: u64) {
    SCREENS.with_borrow_mut(|screens| screens.attached.retain(|screen| screen.channel != channel));
}

pub fn is_attached(channel: u64) -> bool {
    SCREENS.with_borrow_mut(|screens| screens.find(channel).is_some())
}

/// The screen of `channel` wants the clipboard events, through `sender`, or no more.
pub fn takes_part(channel: u64, sender: Option<Sender>) {
    attached(channel);
    SCREENS.with_borrow_mut(|screens| {
        if let Some(screen) = screens.find(channel) {
            screen.sender = sender;
            if sender.is_none() {
                screen.outside_newer = false;
            }
        }
    });
}

/// The screen of `channel` noticed that its clipboard changed outside of rvim.
pub fn mark_outside_changed(channel: u64) {
    SCREENS.with_borrow_mut(|screens| {
        if let Some(screen) = screens.find(channel)
            && screen.sender.is_some()
        {
            screen.outside_newer = true;
        }
    });
}

/// Clears `outside_newer` for `channel` (after a plain put timed out or got an empty clipboard).
pub fn clear_outside_changed(channel: u64) {
    SCREENS.with_borrow_mut(|screens| {
        if let Some(screen) = screens.find(channel) {
            screen.outside_newer = false;
        }
    });
}

/// The editor wrote to the unnamed register: it is now newer than every screen's clipboard.
pub fn unnamed_written() {
    SCREENS.with_borrow_mut(|screens| {
        for screen in &mut screens.attached {
            screen.outside_newer = false;
        }
    });
}

/// Whether the current participating screen has a clipboard change newer than the unnamed register.
pub fn outside_is_newer() -> bool {
    if !ALLOWED.get() {
        return false;
    }
    SCREENS.with_borrow(|screens| {
        screens
            .current()
            .is_some_and(|screen| screen.sender.is_some() && screen.outside_newer)
    })
}

/// A key or a mouse event came from `channel`, which can be a script and no screen.
pub fn typed_at(channel: u64) {
    SCREENS.with_borrow_mut(|screens| {
        if screens.typed != channel && screens.find(channel).is_some() {
            screens.typed = channel;
        }
    });
}

/// The channel of the screen whose clipboard is used now, if there is one that takes part.
pub fn current() -> Option<u64> {
    if !ALLOWED.get() {
        return None;
    }
    SCREENS.with_borrow(|screens| {
        let screen = screens.current()?;
        screen.sender.map(|_| screen.channel)
    })
}

/// Tells the screen of `channel`. False when it is gone.
pub fn tell(channel: u64, event: &Event<'_>) -> bool {
    let sender = SCREENS.with_borrow_mut(|screens| screens.find(channel)?.sender);
    if let Some(send) = sender {
        send(channel, event);
        if matches!(event, Event::Set { .. }) {
            COPIED_TO.set(Some(channel));
        }
    }
    sender.is_some()
}

/// The channel that got the last copy. The editor does not end before that is written.
pub fn copied_to() -> Option<u64> {
    COPIED_TO.get()
}

/// Keeps what a screen answered until [`take_answer`].
pub fn answered(answer: Answer) {
    ANSWER.set(Some(answer));
}

pub fn take_answer() -> Option<Answer> {
    ANSWER.take()
}

/// In the process of a terminal screen: `reply` gets each OSC that the terminal sends, and says whether it was for it.
pub fn on_terminal_reply(reply: TerminalReply) {
    TERMINAL_REPLY.set(Some(reply));
}

/// The terminal sent an OSC. Whether [`on_terminal_reply`] took it.
pub fn terminal_replied(text: &[u8]) -> bool {
    TERMINAL_REPLY.get().is_some_and(|reply| reply(text))
}

/// In the process of a terminal screen: `hook` runs right before keys are sent to the server.
pub fn on_before_key(hook: Hook) {
    BEFORE_KEY.set(Some(hook));
}

/// Called right before the terminal screen sends keys to the server.
pub fn before_key_send() {
    if let Some(hook) = BEFORE_KEY.get() {
        hook();
    }
}

/// In the process of a terminal screen: `hook` runs when the terminal gains focus.
pub fn on_focus_gained(hook: Hook) {
    FOCUS_GAINED.set(Some(hook));
}

/// Called when the terminal screen gains focus.
pub fn focus_gained() {
    if let Some(hook) = FOCUS_GAINED.get() {
        hook();
    }
}

/// Looks at what a script sends to the terminal: whether it writes to the clipboard there by itself (OSC 52).
pub fn script_sent(sequence: &[u8]) {
    let mut rest = sequence;
    while let Some(at) = memchr::memmem::find(rest, b"\x1b]52;") {
        rest = &rest[at + 5..];
        let Some(end) = memchr::memchr(b';', rest) else {
            return;
        };
        let (targets, text) = (&rest[..end], &rest[end + 1..]);
        if text.first() == Some(&b'?') {
            continue;
        }
        // Without a target it is the clipboard, or whatever the terminal takes for that.
        for (selection, letters) in [
            (Selection::Clipboard, &b"cs"[..]),
            (Selection::Primary, b"p"),
        ] {
            if targets.iter().any(|letter| letters.contains(letter))
                || (targets.is_empty() && selection == Selection::Clipboard)
            {
                WRITTEN.with(|written| {
                    let count = &written[selection.index()];
                    count.set(count.get().wrapping_add(1));
                });
            }
        }
    }
}

/// How many times [`script_sent`] saw a script write to `selection`.
pub fn written_by_scripts(selection: Selection) -> u32 {
    WRITTEN.with(|written| written[selection.index()].get())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ignore(_: u64, _: &Event<'_>) {}

    #[test]
    fn the_screen_of_the_last_key_is_the_current_one() {
        assert_eq!(current(), None);
        takes_part(4, Some(ignore));
        takes_part(7, Some(ignore));
        assert_eq!(current(), None, "not allowed yet");
        allow();
        assert_eq!(current(), Some(4), "without a key the oldest one");
        typed_at(7);
        assert_eq!(current(), Some(7));
        typed_at(99);
        assert_eq!(current(), Some(7), "a script presses no key");
        attached(9);
        assert_eq!(current(), Some(7));
        typed_at(9);
        assert_eq!(current(), None, "this one does not take part");
        detached(9);
        assert_eq!(current(), Some(4));
        assert!(tell(
            7,
            &Event::Get {
                selection: Selection::Primary,
                request: 1,
                named: true
            }
        ));
        detached(7);
        assert!(!tell(
            7,
            &Event::Get {
                selection: Selection::Primary,
                request: 1,
                named: true
            }
        ));
    }

    #[test]
    fn a_script_that_writes_the_clipboard_itself_is_seen() {
        let counts = || [Selection::Clipboard, Selection::Primary].map(written_by_scripts);
        let before = counts();
        let added = || {
            let now = counts();
            [now[0] - before[0], now[1] - before[1]]
        };
        for other in [
            &b"\x1b]52;c;?\x07"[..],
            b"\x1b]2;title\x07",
            b"52;c;eA==",
            b"\x1b]52;c",
        ] {
            script_sent(other);
        }
        assert_eq!(added(), [0, 0]);
        script_sent(b"\x1b]52;c;eA==\x1b\\");
        assert_eq!(added(), [1, 0]);
        script_sent(b"\x1bPtmux;\x1b\x1b]52;p;eA==\x07\x1b\\");
        assert_eq!(added(), [1, 1]);
        script_sent(b"\x1b]52;;eA==\x07\x1b]52;pc;eA==\x07");
        assert_eq!(added(), [3, 2]);
    }

    #[test]
    fn outside_newer_is_per_screen_and_cleared_by_unnamed_write() {
        SCREENS.with_borrow_mut(|screens| *screens = Screens::default());
        ALLOWED.set(false);
        takes_part(10, Some(ignore));
        takes_part(20, Some(ignore));
        attached(30);
        mark_outside_changed(10);
        mark_outside_changed(30);
        assert!(!outside_is_newer(), "not allowed yet");
        allow();
        assert!(outside_is_newer(), "oldest screen 10 reported change");
        typed_at(20);
        assert!(!outside_is_newer(), "screen 20 has no outside change");
        typed_at(30);
        assert!(!outside_is_newer(), "non-participating screen 30 ignored");
        typed_at(10);
        assert!(outside_is_newer(), "back on screen 10");
        unnamed_written();
        assert!(!outside_is_newer(), "unnamed write clears all screens");
        mark_outside_changed(20);
        assert!(!outside_is_newer(), "still on screen 10");
        typed_at(20);
        assert!(outside_is_newer(), "screen 20 reported change");
        clear_outside_changed(20);
        assert!(
            !outside_is_newer(),
            "timeout or empty clipboard clears screen 20 until next notice"
        );
        mark_outside_changed(20);
        assert!(outside_is_newer(), "next notice sets screen 20 again");
        detached(20);
        assert!(!outside_is_newer(), "detached screen's flag is gone");
    }
}
