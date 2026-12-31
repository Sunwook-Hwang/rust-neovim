//! The clipboard that the user looks at, for the events `clipboard_set` and `clipboard_get`: the one of this machine, or
//! with OSC 52 the one where the terminal is. The editor hears of both the same way.
#![forbid(unsafe_code)]

use super::{Tui, state::with_active};
use crate::{
    event::{loop_state, packer::Item},
    input::tui::stream::send,
    runtime_rs::uv::timer::{self as uv_timer, TimerId},
};
use reovim_base::codec::{
    base64_decode_into, base64_decoded_len, base64_encode_into, base64_encoded_len,
};
use reovim_clipboard::{Route, Selection, Terminal, UNKNOWN_IS_SURE_OF, Worker};
use std::time::{Duration, Instant};

const CHECK_INTERVAL: Duration = Duration::from_millis(100);
const TERMINAL_QUIET_MS: u64 = 1000;
const TERMINAL_QUIET: Duration = Duration::from_millis(TERMINAL_QUIET_MS);

#[derive(Default)]
pub(super) struct Clipboard {
    route: Option<Route>,
    worker: Worker,
    /// The request that the terminal was asked for last.
    asked: Option<i64>,
    /// When we last checked this machine's clipboard for an external copy.
    last_check: Option<Instant>,
    /// While `now < quiet_until` after an OSC 52 copy on a `maybe_here` terminal, every change to
    /// this machine's clipboard is treated as our terminal's delayed write-back.
    quiet_until: Option<Instant>,
    /// Fires at the end of the 1 s quiet window to take the new clipboard count as the baseline.
    rebase_timer: Option<TimerId>,
    /// What such a terminal was sent last in that window: this machine's clipboard may not have it yet.
    on_its_way: Option<Vec<u8>>,
}

fn selection(name: &[u8]) -> Selection {
    if name == b"primary" {
        Selection::Primary
    } else {
        Selection::Clipboard
    }
}

fn answer(request: i64, text: Option<&[u8]>, reason: Option<&str>) {
    let item = |value: Option<_>| value.map_or(Item::Nil, Item::Text);
    let answer = [
        Item::Integer(request),
        item(text),
        item(reason.map(str::as_bytes)),
    ];
    send(
        c"nvim_ui_term_event",
        &[Item::Text(b"clipboard"), Item::List(&answer)],
    );
}

/// Shows the user `why`: a text is not where they expect it.
fn notice(why: &str) {
    answer(0, None, Some(why));
}

/// Tells the editor that the clipboard on this screen changed outside of rvim.
fn notify_changed() {
    answer(0, None, Some("changed"));
}

/// Whether this route reads the clipboard of the local machine (and therefore checks for external copies).
fn reads_here(route: Route) -> bool {
    matches!(
        route,
        Route::System
            | Route::Terminal(Terminal {
                maybe_here: true,
                ..
            })
    )
}

/// What a key or focus-gain look should do given the throttle and terminal quiet window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LookAction {
    /// Inside the 1 s quiet window or within 100 ms of the last key look.
    Skip,
    /// The 1 s quiet window just expired before its timer fired: rebase count without notifying.
    Rebase,
    /// Perform the metadata-only change check now.
    Check,
}

fn plan_look(
    now: Instant,
    last_check: Option<Instant>,
    quiet_until: Option<Instant>,
    bypass_throttle: bool,
) -> LookAction {
    if let Some(until) = quiet_until {
        return if now < until {
            LookAction::Skip
        } else {
            LookAction::Rebase
        };
    }
    if bypass_throttle
        || last_check.is_none_or(|last| now.saturating_duration_since(last) >= CHECK_INTERVAL)
    {
        LookAction::Check
    } else {
        LookAction::Skip
    }
}

fn size(bytes: usize) -> String {
    match bytes {
        0..1_048_576 => format!("{} KB", bytes.div_ceil(1024)),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

fn osc52(target: u8, text: &[u8]) -> Vec<u8> {
    let mut sequence = vec![0x1b, b']', b'5', b'2', b';', target, b';'];
    let start = sequence.len();
    sequence.resize(start + base64_encoded_len(text.len()), 0);
    base64_encode_into(text, &mut sequence[start..]);
    sequence.extend_from_slice(b"\x1b\\");
    sequence
}

/// The text in the terminal's answer `52;c;…`, `None` when it is something else.
fn osc52_text(reply: &[u8]) -> Option<Vec<u8>> {
    let rest = reply.strip_prefix(b"52;")?;
    let encoded = &rest[memchr::memchr(b';', rest)? + 1..];
    let mut text = vec![0; base64_decoded_len(encoded)?];
    let size = base64_decode_into(encoded, &mut text)?;
    text.truncate(size);
    Some(text)
}

/// An OSC that the terminal sent. Whether it was the answer to `clipboard_get`, which nobody else asked for.
fn terminal_replied(reply: &[u8]) -> bool {
    if !reply.starts_with(b"52;") {
        return false;
    }
    let Some(request) = with_active(|tui| tui.clipboard.asked.take()).flatten() else {
        return false;
    };
    match osc52_text(reply) {
        Some(text) => answer(request, Some(&text), None),
        None => answer(
            request,
            None,
            Some("clipboard: the answer of the terminal is not base64"),
        ),
    }
    true
}

fn on_before_key() {
    with_active(|tui| tui.clipboard.check_change(false));
}

fn on_focus_gained() {
    with_active(|tui| tui.clipboard.check_change(true));
}

fn on_rebase_timer() {
    with_active(|tui| tui.clipboard.finish_terminal_quiet());
}

impl Clipboard {
    /// Registers input-stream hooks for external clipboard checks (no OS clipboard call yet).
    pub(super) fn install_hooks(&mut self) {
        reovim_base::clipboard_screens::on_before_key(on_before_key);
        reovim_base::clipboard_screens::on_focus_gained(on_focus_gained);
    }

    fn route(&mut self) -> Route {
        *self.route.get_or_insert_with(|| {
            reovim_base::clipboard_screens::on_terminal_reply(terminal_replied);
            reovim_clipboard::route(|name| std::env::var(name).ok())
        })
    }

    /// Runs once after startup settles: asks the worker thread whether the clipboard advertises text.
    pub(super) fn on_startup(&mut self) {
        if !reovim_base::editor_globals::ui_client_attached() || !reads_here(self.route()) {
            return;
        }
        self.last_check = Some(Instant::now());
        self.worker.check_startup(|| {
            loop_state::schedule_fast(notify_changed);
        });
    }

    /// Starts (or restarts) the 1 s quiet window after sending OSC 52 on a `maybe_here` terminal.
    fn begin_terminal_quiet(&mut self) {
        self.quiet_until = Some(Instant::now() + TERMINAL_QUIET);
        let timer = match self.rebase_timer {
            Some(timer) => Some(timer),
            None => uv_timer::timer_new().ok().inspect(|&t| {
                self.rebase_timer = Some(t);
            }),
        };
        if let Some(timer) = timer {
            let _ = uv_timer::timer_start(timer, TERMINAL_QUIET_MS, 0, on_rebase_timer);
        }
    }

    fn finish_terminal_quiet(&mut self) {
        self.quiet_until = None;
        self.on_its_way = None;
        self.last_check = Some(Instant::now());
        if reads_here(self.route()) {
            self.worker.rebase();
        }
    }

    fn check_change(&mut self, bypass_throttle: bool) {
        if !reovim_base::editor_globals::ui_client_attached() || !reads_here(self.route()) {
            return;
        }
        let now = Instant::now();
        match plan_look(now, self.last_check, self.quiet_until, bypass_throttle) {
            LookAction::Skip => {}
            LookAction::Rebase => self.finish_terminal_quiet(),
            LookAction::Check => {
                self.last_check = Some(now);
                if self.worker.check_changed(|| {
                    loop_state::schedule_fast(notify_changed);
                }) {
                    notify_changed();
                }
            }
        }
    }

    fn write_here(&mut self, selection: Selection, text: &[u8]) {
        let text = String::from_utf8_lossy(text).into_owned();
        self.worker.write(selection, text, |error| {
            loop_state::schedule_fast(move || notice(&format!("clipboard: {error}")));
        });
    }

    fn read_here(&mut self, selection: Selection, request: i64) {
        self.worker.read(selection, move |read| {
            loop_state::schedule_fast(move || match read {
                Ok(text) => answer(request, Some(text.unwrap_or_default().as_bytes()), None),
                Err(error) => answer(request, None, Some(&format!("clipboard: {error}"))),
            });
        });
    }

    /// Before the process ends. The clipboard of a machine takes a moment, and one that does not answer has no more.
    pub(super) fn finish(&mut self) {
        if let Some(timer) = self.rebase_timer.take() {
            let _ = uv_timer::timer_stop(timer);
            uv_timer::timer_close(timer);
        }
        self.worker.finish(Duration::from_secs(1));
    }
}

/// The selection as the terminal calls it. One that never answers knows `c` only.
fn target(selection: Selection, silent: bool) -> u8 {
    if selection == Selection::Primary && !silent {
        b'p'
    } else {
        b'c'
    }
}

/// What to do with `size` bytes for a terminal with this limit.
#[derive(Debug, PartialEq, Eq)]
enum Fits {
    Yes,
    /// No terminal that is known takes less, but this one is not known.
    Perhaps,
    No(usize),
}

fn fits(size: usize, limit: Option<usize>) -> Fits {
    match limit {
        Some(limit) if size > limit => Fits::No(limit),
        None if size > UNKNOWN_IS_SURE_OF => Fits::Perhaps,
        _ => Fits::Yes,
    }
}

impl Tui {
    pub(crate) fn clipboard_set(&mut self, name: &[u8], text: &[u8]) {
        let selection = selection(name);
        let terminal = match self.clipboard.route() {
            Route::System => return self.clipboard.write_here(selection, text),
            Route::Terminal(terminal) => terminal,
        };
        let osc_target = target(selection, terminal.silent);
        let length = size(text.len());
        match fits(text.len(), terminal.limit) {
            Fits::Yes => {}
            Fits::Perhaps => notice(&format!(
                "clipboard: {length} sent, but this terminal may take less and not say so"
            )),
            Fits::No(limit) => {
                let limit = size(limit);
                let end = if terminal.maybe_here {
                    self.clipboard.on_its_way = None;
                    self.clipboard.write_here(selection, text);
                    "copied on this machine only"
                } else {
                    "not copied"
                };
                return notice(&format!(
                    "clipboard: {length} is over the {limit} of the terminal, {end}"
                ));
            }
        }
        if terminal.maybe_here && osc_target == b'c' {
            self.clipboard.begin_terminal_quiet();
            self.clipboard.on_its_way = Some(text.to_vec());
        }
        self.flush_buf();
        self.tty
            .write_long(&osc52(osc_target, text), c"clipboard_set");
    }

    /// With `named`, the user asked for the clipboard. Otherwise a terminal is not asked: it may ask its user.
    pub(crate) fn clipboard_get(&mut self, name: &[u8], request: i64, named: bool) {
        let selection = selection(name);
        match self.clipboard.route() {
            Route::System => self.clipboard.read_here(selection, request),
            Route::Terminal(terminal) if terminal.silent && terminal.maybe_here => {
                match &self.clipboard.on_its_way {
                    Some(text) => answer(request, Some(text), None),
                    None => self.clipboard.read_here(selection, request),
                }
            }
            Route::Terminal(_) if !named => answer(request, None, None),
            Route::Terminal(terminal) if terminal.silent => {
                let why = "clipboard: this terminal does not tell what is in it";
                answer(request, None, Some(why));
            }
            Route::Terminal(_) => {
                self.clipboard.asked = Some(request);
                let query = [b"\x1b]52;", &[target(selection, false)][..], b";?\x1b\\"].concat();
                self.flush_buf();
                self.tty.write(&[&query], c"clipboard_get");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sequence_and_the_answer_have_the_text() {
        let text = "가 😀\n".as_bytes();
        let sequence = osc52(b'c', text);
        assert_eq!(sequence, b"\x1b]52;c;6rCAIPCfmIAK\x1b\\");
        assert_eq!(
            osc52_text(&sequence[2..sequence.len() - 2]).as_deref(),
            Some(text)
        );
        assert_eq!(osc52_text(b"52;;").as_deref(), Some(&b""[..]));
        assert_eq!(osc52_text(b"52;c;a"), None);
        assert_eq!(osc52_text(b"10;rgb:00/00/00"), None);
    }

    #[test]
    fn a_text_over_the_limit_is_not_sent() {
        assert_eq!(fits(10, Some(10)), Fits::Yes);
        assert_eq!(fits(11, Some(10)), Fits::No(10));
        assert_eq!(fits(UNKNOWN_IS_SURE_OF, None), Fits::Yes);
        assert_eq!(fits(UNKNOWN_IS_SURE_OF + 1, None), Fits::Perhaps);
        assert_eq!(
            (size(192 * 1024), size(1_100_000)),
            ("192 KB".into(), "1.0 MB".into())
        );
    }

    #[test]
    fn a_terminal_that_never_answers_has_one_selection() {
        assert_eq!(target(Selection::Primary, false), b'p');
        assert_eq!(target(Selection::Primary, true), b'c');
    }

    #[test]
    fn route_throttle_and_quiet_window_plan_external_looks() {
        assert!(reads_here(Route::System));
        assert!(reads_here(Route::Terminal(Terminal {
            limit: Some(192 * 1024),
            silent: true,
            maybe_here: true,
        })));
        assert!(!reads_here(Route::Terminal(Terminal {
            limit: Some(192 * 1024),
            silent: true,
            maybe_here: false,
        })));
        assert!(!reads_here(Route::Terminal(Terminal {
            limit: None,
            silent: false,
            maybe_here: false,
        })));

        let t0 = Instant::now();
        assert_eq!(plan_look(t0, None, None, false), LookAction::Check);
        assert_eq!(
            plan_look(t0 + Duration::from_millis(99), Some(t0), None, false),
            LookAction::Skip
        );
        assert_eq!(
            plan_look(t0 + Duration::from_millis(100), Some(t0), None, false),
            LookAction::Check
        );
        assert_eq!(
            plan_look(t0 + Duration::from_millis(10), Some(t0), None, true),
            LookAction::Check
        );
        // Inside 1 s terminal quiet window: even focus gain skips the look.
        let quiet = Some(t0 + TERMINAL_QUIET);
        assert_eq!(
            plan_look(t0 + Duration::from_millis(500), None, quiet, true),
            LookAction::Skip
        );
        // Once the 1 s quiet window expires, rebase instead of notifying.
        assert_eq!(
            plan_look(t0 + TERMINAL_QUIET, None, quiet, false),
            LookAction::Rebase
        );
    }
}
