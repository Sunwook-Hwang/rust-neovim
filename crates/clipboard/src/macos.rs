//! The pasteboard of macOS. It has one for both selections.
use crate::{Clipboard, Look, Selection, encode_stamp};
use objc2_app_kit::{NSBitsPerPixelFromDepth, NSPasteboard, NSWindowDepth};
use objc2_foundation::{NSArray, NSData, NSString};
use std::sync::{Mutex, Once};

/// `NSPasteboardTypeString`.
const TEXT: &str = "public.utf8-plain-text";

/// `NSPasteboard` is not safe on two threads at once; every pasteboard access acquires this lock.
/// The key path uses `try_lock` and skips the look when the worker thread holds it.
static PASTEBOARD_LOCK: Mutex<()> = Mutex::new(());

/// The name of a pasteboard; without one it is the general one, where every program copies to.
#[derive(Default)]
pub(crate) struct System(Option<String>);

pub(crate) fn there_is_one() -> bool {
    true
}

pub(crate) fn has_fast_look() -> bool {
    true
}

/// The program is linked with `-delay_framework`: AppKit is loaded by the first call of one of its functions,
/// and looking for its classes is none. This one only takes a number apart.
fn ensure_appkit_loaded() {
    static LOADED: Once = Once::new();
    LOADED.call_once(|| {
        std::hint::black_box(NSBitsPerPixelFromDepth(NSWindowDepth::TwentyfourBitRGB));
    });
}

/// Metadata-only look (`changeCount` and `availableTypeFromArray:`): never reads pasteboard text
/// (so macOS 15.4+ never prompts for pasteboard permission).
fn look_board(board: &NSPasteboard, kind: &NSString) -> Look {
    let stamp = encode_stamp(board.changeCount() as u64);
    let wanted = NSArray::from_slice(&[kind]);
    let has_text = board.availableTypeFromArray(&wanted).is_some();
    Look { stamp, has_text }
}

/// Non-blocking metadata-only look on the general pasteboard for the key path. Only called after
/// the worker thread has completed its startup look (so AppKit is already loaded). Returns `None`
/// if the worker thread currently holds the pasteboard lock.
pub(crate) fn try_fast_look() -> Option<Look> {
    let Ok(_guard) = PASTEBOARD_LOCK.try_lock() else {
        return None;
    };
    Some(objc2::rc::autoreleasepool(|_| {
        let board = NSPasteboard::generalPasteboard();
        look_board(&board, &NSString::from_str(TEXT))
    }))
}

impl System {
    /// Runs `f` with the pasteboard and the type of text under [`PASTEBOARD_LOCK`].
    fn with<R>(&self, f: impl FnOnce(&NSPasteboard, &NSString) -> R) -> R {
        let _guard = PASTEBOARD_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        ensure_appkit_loaded();
        objc2::rc::autoreleasepool(|_| {
            let board = match &self.0 {
                None => NSPasteboard::generalPasteboard(),
                Some(name) => NSPasteboard::pasteboardWithName(&NSString::from_str(name)),
            };
            f(&board, &NSString::from_str(TEXT))
        })
    }
}

impl Clipboard for System {
    fn write(&mut self, _: Selection, text: &str) -> Result<(), String> {
        let taken = self.with(|board, kind| {
            board.clearContents();
            board.setData_forType(Some(&NSData::with_bytes(text.as_bytes())), kind)
        });
        if taken {
            Ok(())
        } else {
            Err("macOS did not take the text".into())
        }
    }

    fn read(&mut self, _: Selection) -> Result<Option<String>, String> {
        Ok(self
            .with(|board, kind| board.dataForType(kind).map(|data| data.to_vec()))
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
    }

    fn look(&mut self) -> Option<Look> {
        Some(self.with(look_board))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// A pasteboard of the test alone, never the general one.
    #[test]
    fn a_pasteboard_keeps_the_text_as_it_is() {
        let mut board = System(Some(format!("rvim-test-{}", std::process::id())));
        let long = "가나다 😀 e\u{301}\n".repeat(60_000);
        board.with(|board, _| board.clearContents());
        let cleared = board.look().unwrap();
        assert!(!cleared.has_text, "cleared pasteboard has no text type");
        let mut last = cleared.stamp;
        for text in ["", "a\n", "한글\t😀\r\nb\0c", &long] {
            board.write(Selection::Clipboard, text).unwrap();
            let now = board.look().unwrap();
            assert_ne!(now.stamp, last, "changeCount advances on write");
            assert!(now.has_text, "written pasteboard advertises text type");
            last = now.stamp;
            assert_eq!(
                board.read(Selection::Primary).unwrap().as_deref(),
                Some(text)
            );
        }
        // Measure 1,000 metadata-only looks on this test-owned pasteboard (never general pasteboard).
        let start = Instant::now();
        for _ in 0..1000 {
            let look = std::hint::black_box(board.look().unwrap());
            assert_eq!(look.stamp, last);
        }
        let us_per_look = start.elapsed().as_secs_f64() * 1_000_000.0 / 1000.0;
        eprintln!("macos named pasteboard look: {us_per_look:.2} us/call (1000 iterations)");
        board.with(|board, _| board.clearContents());
    }
}
