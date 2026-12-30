//! The pasteboard of macOS. It has one for both selections.
use crate::{Clipboard, Selection};
use objc2_app_kit::{NSBitsPerPixelFromDepth, NSPasteboard, NSWindowDepth};
use objc2_foundation::{NSData, NSString};

/// `NSPasteboardTypeString`.
const TEXT: &str = "public.utf8-plain-text";

/// The name of a pasteboard; without one it is the general one, where every program copies to.
#[derive(Default)]
pub(crate) struct System(Option<String>);

pub(crate) fn there_is_one() -> bool {
    true
}

impl System {
    /// Runs `f` with the pasteboard and the type of text.
    fn with<R>(&self, f: impl FnOnce(&NSPasteboard, &NSString) -> R) -> R {
        // The program is linked with `-delay_framework`: AppKit is loaded by the first call of one of its functions,
        // and looking for its classes is none. This one only takes a number apart.
        std::hint::black_box(NSBitsPerPixelFromDepth(NSWindowDepth::TwentyfourBitRGB));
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
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pasteboard of the test alone, never the general one.
    #[test]
    fn a_pasteboard_keeps_the_text_as_it_is() {
        let mut board = System(Some(format!("rvim-test-{}", std::process::id())));
        let long = "가나다 😀 e\u{301}\n".repeat(60_000);
        for text in ["", "a\n", "한글\t😀\r\nb\0c", &long] {
            board.write(Selection::Clipboard, text).unwrap();
            assert_eq!(
                board.read(Selection::Primary).unwrap().as_deref(),
                Some(text)
            );
        }
        board.with(|board, _| board.clearContents());
    }
}
