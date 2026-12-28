//! Buffer renaming, character conversion fallback and line preservation during reads.
use crate::{
    autocmd::{dispatch::reovim_autocmd_do, groups::reovim_autocmd_group_exists},
    filesystem::{
        descriptors::reovim_os_close as close, open_path, operations::os_remove, tempdir,
    },
    storage::memline::{append_current_line, line_text, reovim_ml_delete_current, with_buf_line},
    upcalls_features::reovim_upcall_feat_ex_aborting,
    value::window::{reovim_do_modelines, setfname},
};
use core::ffi::CStr;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::typed_refs::{LiveBuffer, buf};
use std::ffi::CString;

#[inline(always)]
pub(super) const fn events() -> [i32; 4] {
    [
        super::retired::EVENT_BUFDELETE,
        super::retired::EVENT_BUFWIPEOUT,
        super::retired::EVENT_BUFNEW,
        super::retired::EVENT_BUFADD,
    ]
}

/// `readfile_charconvert()`: the file that 'charconvert' made of `name`, opened as `fd`. After an
/// error, which is only a message, `fd` is `name` again.
pub(crate) fn convert(name: &CStr, encoding: &CStr, fd: &mut i32) -> Option<CString> {
    let open = |file: &CStr| open_path(file, super::retired::O_RDONLY, 0);
    let mut temp = tempdir::next_name();
    let error = match &temp {
        None => Some(0),
        Some(temp) => {
            close(*fd);
            *fd = -1;
            if crate::upcalls_l4_eval::reovim_upcall_l4e_v_charconvert(
                encoding, c"utf-8", name, temp,
            ) {
                *fd = open(temp);
                (*fd < 0).then_some(2)
            } else {
                Some(1)
            }
        }
    };
    if let Some(code) = error {
        crate::message::msg_cstr(super::retired::read_conversion_error(code), 0);
        if let Some(temp) = temp.take() {
            os_remove(&temp);
        }
    }
    if *fd < 0 {
        *fd = open(name);
    }
    temp
}
pub(crate) fn set_name(name: Option<&CStr>, short: Option<&CStr>) -> bool {
    let renamed = BufferNumber::of_opt(crate::value::window::host::curbuf_live());
    let apply = |event| {
        crate::autocmd::fire(crate::autocmd::AutoEvent::current(event));
    };
    if renamed.get().is_some_and(|b| b.read(buf::LISTED) != 0) {
        apply(events()[0]);
    }
    apply(events()[1]);
    if reovim_upcall_feat_ex_aborting() {
        return false;
    }
    if !renamed.names(crate::value::window::host::curbuf_live()) {
        super::retired::read_changed_error();
        return false;
    }
    if setfname(
        crate::value::window::host::curbuf_live_mut(),
        name,
        short,
        false,
    ) != 0
        && let Some(mut cur) = reovim_base::live_state::current_buffer_mut()
    {
        let flags = cur.read(buf::FLAGS);
        cur.write(buf::FLAGS, flags | super::retired::BF_NOTEDITED);
    }
    apply(events()[2]);
    if reovim_base::live_state::current_buffer().is_some_and(|b| b.read(buf::LISTED) != 0) {
        apply(events()[3]);
    }
    if reovim_upcall_feat_ex_aborting() {
        return false;
    }
    if reovim_base::live_state::current_buffer().is_some_and(|b| b.first_byte(buf::FILETYPE) == 0) {
        if reovim_autocmd_group_exists(c"filetypedetect") {
            reovim_autocmd_do(c"filetypedetect BufRead", false, None);
        }
        reovim_do_modelines(0);
    }
    true
}
pub(super) fn move_lines(from: LiveBuffer<'_>, to: LiveBuffer<'_>) -> bool {
    let from_ptr = from.as_ptr();
    let to_ptr = to.as_ptr();
    let saved = reovim_base::live_state::current_buffer_ptr();
    reovim_base::live_state::set_current_buffer(reovim_base::typed_refs::LiveBuffer::find(to_ptr));
    let mut n = 1;
    let mut ok = true;
    while n <= from.read(buf::LINES) {
        let copy = with_buf_line(from, n, |line| line_text(line).to_vec());
        ok = append_current_line(n - 1, &copy);
        if !ok {
            break;
        }
        n += 1;
    }
    if ok {
        reovim_base::live_state::set_current_buffer(reovim_base::typed_refs::LiveBuffer::find(
            from_ptr,
        ));
        let mut n = from.read(buf::LINES);
        while n > 0 {
            if reovim_ml_delete_current(n, 0) == 0 {
                ok = false;
                break;
            }
            n -= 1;
        }
    }
    reovim_base::live_state::set_current_buffer(reovim_base::typed_refs::LiveBuffer::find(saved));
    ok
}
