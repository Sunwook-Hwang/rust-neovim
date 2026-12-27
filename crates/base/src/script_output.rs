//! The file that `nvim -w file` writes the typed keys to (nvim's `scriptout`).

use core::cell::{Cell, RefCell};
use core::ffi::CStr;
use std::{fs::File, io::Write};

use crate::text_file::path_of;

thread_local! {
    static OUTPUT: RefCell<Option<File>> = const { RefCell::new(None) };
    /// How many [`Paused`] there are.
    static PAUSED: Cell<u32> = const { Cell::new(0) };
}

/// Opens the file, for `-w` behind what it holds and for `-W` empty. False when that fails.
pub fn open(name: &CStr, append: bool) -> bool {
    let mut options = File::options();
    options.create(true).append(append);
    if !append {
        options.write(true).truncate(true);
    }
    let file = options.open(path_of(name)).ok();
    let is_open = file.is_some();
    OUTPUT.set(file);
    is_open
}

/// Writes one typed byte. Nothing sees an error, as in nvim.
pub fn write(byte: u8) {
    if PAUSED.get() == 0 {
        OUTPUT.with_borrow_mut(|output| {
            if let Some(file) = output {
                let _ = file.write_all(&[byte]);
            }
        });
    }
}

/// While it lives, typed keys are not written.
pub struct Paused(());

impl Paused {
    pub fn start() -> Self {
        PAUSED.set(PAUSED.get() + 1);
        Self(())
    }
}

impl Drop for Paused {
    fn drop(&mut self) {
        PAUSED.set(PAUSED.get() - 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn keys_are_written_unless_paused() {
        let path = std::env::temp_dir().join(format!("script_output_{}", std::process::id()));
        let name = CString::new(path.to_str().expect("a text path")).expect("no NUL");
        assert!(!open(c"/nonexistent-dir/keys", false));
        write(b'x');
        assert!(open(&name, false));
        write(b'a');
        {
            let _outer = Paused::start();
            {
                let _inner = Paused::start();
                write(b'b');
            }
            write(b'c');
        }
        write(b'd');
        assert!(open(&name, true));
        write(b'e');
        assert_eq!(std::fs::read(&path).expect("the file"), b"ade");
        assert!(open(&name, false));
        assert_eq!(std::fs::read(&path).expect("the file"), b"");
        std::fs::remove_file(&path).expect("the file");
    }
}
