//! Cursor shapes, terminal UI options, and screen capture.
use super::{Tui, out, output, read, render, reovim_tui_mouse_off, reovim_tui_mouse_on, write};
use crate::runtime_rs::uv::{error::UvError, legacy, os};
use crate::{
    allocation::xfree,
    cursor::shape::Entry,
    decoration::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair, ApiString},
    grid::controller::abi::reovim_grid_schar_get,
    highlight::HlAttrs,
    input::tui::stream::{boolean, send, string},
    storage::updates::Vector,
    terminfo::{Param, entries::terminfo_info_msg},
};
use core::{
    ffi::CStr,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};
use std::io::Write;

#[repr(C)]
pub(super) struct Style {
    pub(super) cursor_shapes: usize,
    pub(super) showing_mode: usize,
    pub(super) set_cursor_color_as_str: usize,
    pub(super) cursor_has_color: usize,
    pub(super) want_invisible: usize,
    pub(super) out_isatty: usize,
    pub(super) output_handle: usize,
    pub(super) verbose: usize,
    pub(super) title_enabled: usize,
    pub(super) can_set_title: usize,
    pub(super) ti: usize,
    pub(super) term: usize,
    pub(super) terminfo_found_in_db: usize,
    pub(super) ttimeout: usize,
    pub(super) ttimeoutlen: usize,
    pub(super) sync_output: usize,
    pub(super) attrs: usize,
    pub(super) rgb: usize,
    pub(super) is_starting: usize,
    pub(super) screenshot: usize,
    pub(super) bufpos: usize,
    pub(super) clear_screen: i32,
    pub(super) set_cursor_color: i32,
    pub(super) reset_cursor_color: i32,
    pub(super) set_cursor_style: i32,
    pub(super) reset_cursor_style: i32,
    pub(super) to_status_line: i32,
    pub(super) from_status_line: i32,
    pub(super) unix_platform: bool,
}
static ENABLED: AtomicBool = AtomicBool::new(false);
use crate::ffi::libc_ext::{fclose, fopen, fprintf};
unsafe fn tui_cursor_decode_shape(name: *const u8) -> i32 {
    unsafe {
        match CStr::from_ptr(name.cast()).to_bytes() {
            b"block" => 0,
            b"horizontal" => 1,
            b"vertical" => 2,
            _ => {
                crate::logging::log_fmt(
                    3,
                    ptr::null(),
                    c"tui_cursor_decode_shape",
                    line!(),
                    true,
                    format_args!("Unknown shape value '{}'", crate::logging::cstr_lossy(name)),
                );
                0
            }
        }
    }
}
unsafe fn decode_cursor_entry(args: ApiDict) -> Entry {
    unsafe {
        let mut r = ptr::read(
            (&raw mut crate::cursor::shape_retired::shape_table)
                .cast::<crate::cursor::shape::Entry>(),
        );
        for i in 0..args.size {
            let pair = *args.items.add(i);
            match CStr::from_ptr(pair.key.data.cast()).to_bytes() {
                b"cursor_shape" => r.shape = tui_cursor_decode_shape(pair.value.data.string.data),
                b"blinkon" => r.blinkon = pair.value.data.integer as i32,
                b"blinkoff" => r.blinkoff = pair.value.data.integer as i32,
                b"attr_id" => r.id = pair.value.data.integer as i32,
                _ => {}
            }
        }
        r
    }
}
unsafe extern "C" fn reovim_tui_cursor_reset_style(tui: Tui) {
    unsafe {
        output::reovim_tui_terminfo_out(tui, super::retired::style_host().reset_cursor_style);
    }
}
pub(super) unsafe extern "C" fn reovim_tui_mode_info_set(tui: Tui, enabled: bool, args: ApiArray) {
    unsafe {
        ENABLED.store(enabled, Ordering::Relaxed);
        if !enabled {
            reovim_tui_cursor_reset_style(tui);
            return;
        }
        let h = super::retired::style_host();
        let shapes = tui.byte_add(h.cursor_shapes).cast::<Entry>();
        for i in 0..args.size {
            shapes
                .add(i)
                .write(decode_cursor_entry((*args.items.add(i)).data.dict));
        }
        reovim_tui_set_mode(tui, read(tui, h.showing_mode));
    }
}
unsafe extern "C" fn reovim_tui_set_mode(tui: Tui, mode: i32) {
    unsafe {
        let h = super::retired::style_host();
        if !ENABLED.load(Ordering::Relaxed) {
            reovim_tui_cursor_reset_style(tui);
            return;
        }
        let c = &*tui
            .byte_add(h.cursor_shapes)
            .cast::<Entry>()
            .add(mode as usize);
        let attrs = &*tui.byte_add(h.attrs).cast::<Vector<HlAttrs>>();
        if c.id != 0 && c.id < attrs.size as i32 && read::<bool>(tui, h.rgb) {
            let a = *attrs.items.add(c.id as usize);
            let hide = a.hl_blend == 100;
            write(tui, h.want_invisible, hide);
            if !hide && a.rgb_ae_attr & 1 != 0 {
                output::reovim_tui_terminfo_out(tui, h.reset_cursor_color);
            } else if !hide && a.rgb_bg_color >= 0 {
                let mut params = [Param::default(); 9];
                let mut hex = [0u8; 8];
                if read::<bool>(tui, h.set_cursor_color_as_str) {
                    let _ = write!(&mut hex[..7], "#{:06x}", a.rgb_bg_color);
                    params[0].string = hex.as_ptr();
                } else {
                    params[0] = Param::number(a.rgb_bg_color.into());
                }
                output::reovim_tui_terminfo_print(tui, h.set_cursor_color, &mut params);
                write(tui, h.cursor_has_color, true);
            }
        } else if c.id == 0
            && (read::<bool>(tui, h.want_invisible) || read::<bool>(tui, h.cursor_has_color))
        {
            write(tui, h.want_invisible, false);
            write(tui, h.cursor_has_color, false);
            output::reovim_tui_terminfo_out(tui, h.reset_cursor_color);
        }
        let shape = match c.shape {
            0 => 1,
            1 => 3,
            _ => 5,
        };
        output::reovim_tui_terminfo_print_num(
            tui,
            h.set_cursor_style,
            shape + i32::from(c.blinkon == 0 || c.blinkoff == 0),
            0,
            0,
        );
    }
}
pub(super) unsafe extern "C" fn reovim_tui_mode_change(tui: Tui, mode: i64) {
    unsafe {
        let h = super::retired::style_host();
        let starting = read::<bool>(tui, h.is_starting);
        if h.unix_platform
            && starting
            && read::<bool>(tui, h.out_isatty)
            && !*(&raw const crate::startup::globals_retired::stdin_isatty).cast::<bool>()
        {
            for tty_mode in [0, 2] {
                let ret = legacy::set_tty_mode(tui.byte_add(h.output_handle), tty_mode);
                if ret != 0 {
                    crate::logging::log_fmt(
                        4,
                        ptr::null(),
                        c"tui_mode_change",
                        line!(),
                        true,
                        format_args!(
                            "uv_tty_set_mode failed: {}",
                            crate::logging::cstr_lossy(UvError(ret).message_ptr()),
                        ),
                    );
                }
            }
        }
        reovim_tui_set_mode(tui, mode as i32);
        if starting && read::<i64>(tui, h.verbose) >= 3 {
            reovim_tui_show_verbose_terminfo(tui);
        }
        write(tui, h.is_starting, false);
        write(tui, h.showing_mode, mode as i32);
    }
}
pub(super) unsafe extern "C" fn reovim_tui_set_title(tui: Tui, title: ApiString) {
    unsafe {
        let h = super::retired::style_host();
        if !read::<bool>(tui, h.can_set_title) {
            return;
        }
        if title.size > 4096 {
            crate::logging::log_cstr(
                4,
                ptr::null(),
                c"tui_set_title",
                line!(),
                true,
                c"set_title: title string too long!",
            );
        }
        if (1..=4096).contains(&title.size) {
            if !read::<bool>(tui, h.title_enabled) {
                out(tui, b"\x1b[22;0t");
                write(tui, h.title_enabled, true);
            }
            if 65535 - read::<usize>(tui, h.bufpos) < title.size + 256 {
                output::reovim_tui_flush_buf(tui);
            }
            output::reovim_tui_terminfo_out(tui, h.to_status_line);
            output::reovim_tui_out(tui, title.data, title.size);
            output::reovim_tui_terminfo_out(tui, h.from_status_line);
        } else if read::<bool>(tui, h.title_enabled) {
            out(tui, b"\x1b[23;0t");
            write(tui, h.title_enabled, false);
        }
    }
}
pub(super) unsafe extern "C" fn reovim_tui_screenshot(tui: Tui, path: ApiString) {
    unsafe {
        let f = fopen(path.data, c"w".as_ptr().cast());
        if f.is_null() {
            return;
        }
        let h = super::retired::style_host();
        let g = render::grid(tui);
        output::reovim_tui_flush_buf(tui);
        (*g).row = 0;
        (*g).col = 0;
        write(tui, h.screenshot, f);
        fprintf(f, c"%d,%d\n".as_ptr().cast(), (*g).height, (*g).width);
        output::reovim_tui_terminfo_out(tui, h.clear_screen);
        for row in 0..(*g).height {
            render::reovim_tui_cursor_goto(tui, row, 0);
            let line = *(*g).cells.add(row as usize);
            for col in 0..(*g).width {
                let cell = *line.add(col as usize);
                let mut buf = [0u8; 32];
                reovim_grid_schar_get(
                    buf.as_mut_ptr(),
                    cell.data,
                    &raw const crate::grid::retired::reovim_grid_host,
                );
                render::reovim_tui_print_cell(tui, buf.as_ptr(), cell.attr);
            }
        }
        output::reovim_tui_flush_buf(tui);
        write(tui, h.screenshot, ptr::null_mut::<core::ffi::c_void>());
        fclose(f);
    }
}
pub(super) unsafe extern "C" fn reovim_tui_option_set(tui: Tui, name: ApiString, value: ApiObject) {
    unsafe {
        let h = super::retired::style_host();
        let m = super::retired::modes();
        match CStr::from_ptr(name.data.cast()).to_bytes() {
            b"mousemoveevent" => {
                let on = value.data.boolean;
                let enabled = read::<bool>(tui, m.mouse);
                if read::<bool>(tui, m.mouse_move) != on {
                    if enabled {
                        reovim_tui_mouse_off(tui);
                    }
                    write(tui, m.mouse_move, on);
                    if enabled {
                        reovim_tui_mouse_on(tui);
                    }
                }
            }
            b"termguicolors" => {
                let rgb = value.data.boolean;
                let g = render::grid(tui);
                write(tui, h.rgb, rgb);
                write(tui, m.attr, -1i32);
                render::events::reovim_tui_invalidate(tui, 0, (*g).height, 0, (*g).width);
                if *(&raw const crate::startup::globals_retired::ui_client_channel_id).cast::<u64>()
                    != 0
                {
                    send(
                        c"nvim_ui_set_option",
                        &mut [string(b"rgb".as_ptr(), 3), boolean(rgb)],
                    );
                }
            }
            b"ttimeout" => write(tui, h.ttimeout, value.data.boolean),
            b"ttimeoutlen" => write(tui, h.ttimeoutlen, value.data.integer),
            b"verbose" => write(tui, h.verbose, value.data.integer),
            b"termsync" => write(tui, h.sync_output, value.data.boolean),
            _ => {}
        }
    }
}
pub(super) unsafe extern "C" fn reovim_tui_chdir(path: ApiString) {
    unsafe {
        let ret = os::chdir_legacy(path.data);
        if ret != 0 {
            crate::logging::log_fmt(
                4,
                ptr::null(),
                c"tui_chdir",
                line!(),
                true,
                format_args!(
                    "Failed to chdir to {}: {}",
                    crate::logging::cstr_lossy(path.data),
                    crate::logging::cstr_lossy(UvError(ret).message_ptr()),
                ),
            );
        }
    }
}
fn array(parts: &mut [ApiObject]) -> ApiObject {
    ApiObject {
        kind: 5,
        data: ApiData {
            array: ApiArray {
                size: parts.len(),
                capacity: parts.len(),
                items: parts.as_mut_ptr(),
            },
        },
    }
}
unsafe extern "C" fn reovim_tui_show_verbose_terminfo(tui: Tui) {
    unsafe {
        let h = super::retired::style_host();
        let text = terminfo_info_msg(
            &*tui.byte_add(h.ti).cast(),
            read(tui, h.term),
            read(tui, h.terminfo_found_in_db),
        );
        let title = string(b"Title".as_ptr(), 5);
        let banner = b"\n\n--- Terminal info --- {{{\n";
        let mut first = [string(banner.as_ptr(), banner.len()), title];
        let mut info = [string(text.data, text.size)];
        let mut end = [string(b"}}}\n".as_ptr(), 4), title];
        let mut chunks = [array(&mut first), array(&mut info), array(&mut end)];
        let mut opts = [ApiPair {
            key: ApiString {
                data: b"verbose".as_ptr().cast_mut(),
                size: 7,
            },
            value: boolean(true),
        }];
        let dict = ApiObject {
            kind: 6,
            data: ApiData {
                dict: ApiDict {
                    size: 1,
                    capacity: 1,
                    items: opts.as_mut_ptr(),
                },
            },
        };
        send(c"nvim_echo", &mut [array(&mut chunks), boolean(true), dict]);
        xfree(text.data.cast());
    }
}
