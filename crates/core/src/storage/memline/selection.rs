//! Unique swap selection owns collision checks and SwapExists choice transitions.
use super::{
    discovery::{self, SwapExistsChoice},
    lifecycle, native, report, *,
};
use core::ffi::CStr;
use reovim_base::{
    buffer_store::BufferNumber,
    text::OptionParts,
    typed_refs::{LiveBuffer, buf},
};
use std::ffi::CString;

/// `BF_DUMMY`, `BF_RECOVERED`, `B0_SAME_DIR`
const DUMMY_FLAG: i32 = 128;
const RECOVERED_FLAG: i32 = 1;
const SAME_DIRECTORY_FLAG: u8 = 4;
/// `SHM_ATTENTION`
const ATTENTION_FLAG: u8 = b'A';
/// `{SEA_NONE, SEA_READONLY, SEA_RECOVER, SEA_QUIT}`
const ACTIONS: [i32; 4] = [0, 4, 3, 2];

#[inline]
fn is_swp_extension(name: &[u8]) -> bool {
    name.ends_with(b"wp")
}

/// Decrements the trailing two letters of a swapfile extension (`.swp` -> `.swo`,
/// `.swa` -> `.svz`), returning `false` when `.saa` is exhausted.
fn decrement_swap_extension(name: &mut [u8]) -> bool {
    let len = name.len();
    if len < 2 {
        return false;
    }
    if name[len - 1] == b'a' {
        if name[len - 2] == b'a' {
            return false;
        }
        name[len - 2] -= 1;
        name[len - 1] = b'z';
    } else {
        name[len - 1] -= 1;
    }
    true
}

/// Whether the swap file `name` belongs to another file than the one of `buffer`.
fn is_of_another_file(buffer: LiveBuffer<'_>, name: &CStr) -> bool {
    let Ok(block) = native::read_zero_block(name) else {
        return false;
    };
    native::set_proc_running(lifecycle::reovim_storage_process_running(
        &block,
        Some(name),
    ));
    let full = buffer.read_cstr(buf::FULL_NAME);
    let original = CStr::from_bytes_until_nul(&block.filename).unwrap_or_default();
    if block.filename[898] & SAME_DIRECTORY_FLAG != 0
        && full.as_deref().is_some_and(|full| {
            native::same_tail(full, original) && native::same_directory(name, full)
        })
    {
        return false;
    }
    let mut expanded = vec![0u8; lifecycle::PATH_CAPACITY];
    native::expand(original, &mut expanded);
    lifecycle::reovim_storage_compare_inode(
        full.as_deref(),
        CStr::from_bytes_until_nul(&expanded).ok(),
        le4_to_long(block.inode),
    )
}

/// Decides what to do about the swap file `name` that `buffer` finds in its place: deletes a useless
/// one, or else asks the `SwapExists` autocommands and then the user.
///
/// Both can wipe out the buffer, so it is looked up again for each step.
fn choose(buffer: BufferNumber, name: &CStr) -> SwapExistsChoice {
    use reovim_base::editor_globals as globals;
    let mut choice = SwapExistsChoice::None;
    if let Some(live) = buffer.get() {
        if live
            .read_cstr(buf::FNAME)
            .is_some_and(|name| crate::filesystem::os_path_exists(&name))
            && lifecycle::reovim_storage_swap_unchanged(name)
        {
            choice = SwapExistsChoice::Delete;
            if reovim_base::option_values::VERBOSE.get() > 0 {
                native::selection_message(native::SelectionNotice::DeletingUnused);
            }
        } else if globals::swap_exists_action() != ACTIONS[0]
            && live
                .read_cstr(buf::FNAME)
                .is_some_and(|file| native::has_swap_event(&file, live))
        {
            choice = discovery::reovim_storage_swap_exists(live, name);
        }
    }
    if choice == SwapExistsChoice::None && globals::swap_exists_action() == ACTIONS[1] {
        choice = SwapExistsChoice::OpenReadOnly;
    }
    native::set_proc_running(0);
    if choice == SwapExistsChoice::None
        && let Some(live) = buffer.get()
    {
        globals::adjust_no_wait_return(1);
        let mut message = Vec::with_capacity(native::IOSIZE);
        let display = native::home_name(name);
        report::attention(live, name, Some(&display), &mut message);
        globals::set_got_int(false);
        native::flush_input();
        if globals::swap_exists_action() != ACTIONS[0] {
            report::append_dialog_tail(&mut message, display.to_bytes());
            message.push(0);
            let running = native::proc_running() != 0;
            let text = CStr::from_bytes_until_nul(&message).unwrap_or_default();
            choice =
                SwapExistsChoice::from_dialog_result(native::swap_dialog(text, running), running);
            native::msg_reset_scroll();
        } else {
            native::swap_multiline(&message);
        }
        globals::adjust_no_wait_return(-1);
    }
    choice
}

/// Does what was chosen about the swap file `name`.
fn apply(choice: SwapExistsChoice, buffer: BufferNumber, name: &CStr) {
    use reovim_base::editor_globals as globals;
    match choice {
        SwapExistsChoice::OpenReadOnly => {
            if let Some(mut live) = buffer.get_mut() {
                live.write(buf::READONLY, 1);
            }
        }
        SwapExistsChoice::EditAnyway => {}
        SwapExistsChoice::Recover => globals::set_swap_exists_action(ACTIONS[2]),
        SwapExistsChoice::Delete => {
            native::os_remove(name);
        }
        SwapExistsChoice::Quit => globals::set_swap_exists_action(ACTIONS[3]),
        SwapExistsChoice::Abort => {
            globals::set_swap_exists_action(ACTIONS[3]);
            globals::set_got_int(true);
        }
        SwapExistsChoice::None => {
            native::selection_message(native::SelectionNotice::Newline);
            if globals::msg_silent() == 0 {
                globals::set_need_wait_return(true);
            }
        }
    }
}

/// Finds a name for the swap file of `buffer` in the next directory of `parts`.
///
/// When another swap file has the name, autocommands and a prompt run: the buffer can be wiped out
/// or unloaded when this returns. That is why it takes a number, and the caller has to use it again.
pub fn select_swap(
    buffer: BufferNumber,
    parts: &mut OptionParts<'_>,
    old: Option<&CStr>,
    found_directory: &mut bool,
) -> Option<CString> {
    let mut directory_buf = parts.next().unwrap_or_default().into_owned();
    directory_buf.push(0);
    let file = buffer.get()?.text_ptr(buf::FNAME);
    // SAFETY: `file` is null or the name of a live buffer, and nothing ran since it was read;
    // `directory_buf` is writable and ends with a NUL.
    let mut candidate =
        unsafe { discovery::reovim_storage_make_swap(file, directory_buf.as_mut_ptr()) }
            .filter(|name| !name.is_empty());
    let mut selected = None;
    while let Some(name) = candidate.take() {
        if !native::link_exists(&name) || old.is_some_and(|old| native::same_name(&name, old)) {
            selected = Some(name);
            break;
        }
        if is_swp_extension(name.to_bytes())
            && !reovim_base::editor_globals::recoverymode()
            && let Some(live) = buffer.get()
            && !live.text_ptr(buf::FNAME).is_null()
            && !live.read(buf::HELP)
            && live.read(buf::FLAGS) & DUMMY_FLAG == 0
            && !is_of_another_file(live, &name)
            && crate::value::window::host::curbuf_live()
                .is_some_and(|current| current.read(buf::FLAGS) & RECOVERED_FLAG == 0)
            && !reovim_base::option_values::SHORTMESS.has_flag(ATTENTION_FLAG)
        {
            let choice = choose(buffer, &name);
            apply(choice, buffer, &name);
            if choice != SwapExistsChoice::None && !crate::filesystem::os_path_exists(&name) {
                selected = Some(name);
                break;
            }
        }
        let mut name = name.into_bytes();
        if !decrement_swap_extension(&mut name) {
            native::selection_message(native::SelectionNotice::TooManySwapFiles);
            break;
        }
        candidate = CString::new(name).ok();
    }
    let directory = CStr::from_bytes_until_nul(&directory_buf).unwrap_or_default();
    if native::os_isdir(directory) {
        *found_directory = true;
    } else if !*found_directory && parts.rest().is_empty() {
        native::make_directory(directory);
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swp_extension_check_handles_short_and_normal_names() {
        assert!(!is_swp_extension(b""));
        assert!(!is_swp_extension(b"p"));
        assert!(is_swp_extension(b".foo.swp"));
        assert!(!is_swp_extension(b".foo.swo"));
    }

    #[test]
    fn decrement_swap_extension_steps_and_exhausts_at_saa() {
        let mut s = *b".foo.swp";
        assert!(decrement_swap_extension(&mut s));
        assert_eq!(&s, b".foo.swo");

        let mut borrow_wrap = *b".foo.swa";
        assert!(decrement_swap_extension(&mut borrow_wrap));
        assert_eq!(&borrow_wrap, b".foo.svz");

        let mut exhausted = *b".foo.saa";
        assert!(!decrement_swap_extension(&mut exhausted));
        assert_eq!(&exhausted, b".foo.saa");
    }
}
