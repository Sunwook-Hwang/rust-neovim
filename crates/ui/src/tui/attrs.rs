//! Convert cell highlighting to terminal attributes, colors and OSC 8 hyperlinks.
use super::{
    Tui, out,
    output::{self, reovim_tui_terminfo_out as ti, reovim_tui_terminfo_print_num as num},
    read, write,
};
use crate::{
    allocation::xstrdup, format::output::Builder, garray::array_host, highlight::HlAttrs,
    maps::reovim_mh_put, storage::updates::Vector, terminfo::Param,
};

#[repr(C)]
pub(super) struct Attrs {
    pub(super) attrs: usize,
    pub(super) rgb: usize,
    pub(super) clear_attrs: usize,
    pub(super) default_attr: usize,
    pub(super) enter_altfont_mode: usize,
    pub(super) url: usize,
    pub(super) urlbuf: usize,
    pub(super) bce: usize,
    pub(super) can_clear_attr: usize,
    pub(super) set_underline_style: i32,
    pub(super) set_attributes: i32,
    pub(super) exit_attribute_mode: i32,
    pub(super) enter_bold_mode: i32,
    pub(super) enter_underline_mode: i32,
    pub(super) enter_standout_mode: i32,
    pub(super) enter_reverse_mode: i32,
    pub(super) enter_dim_mode: i32,
    pub(super) enter_blink_mode: i32,
    pub(super) enter_italics_mode: i32,
    pub(super) enter_strikethrough_mode: i32,
    pub(super) enter_secure_mode: i32,
    pub(super) set_rgb_foreground: i32,
    pub(super) set_rgb_background: i32,
    pub(super) set_a_foreground: i32,
    pub(super) set_a_background: i32,
}
pub(crate) unsafe extern "C" fn reovim_tui_add_url(url: *const u8) -> i32 {
    unsafe {
        if url.is_null() {
            return -1;
        }
        let set = super::retired::urls();
        let mut status = 0;
        let idx = reovim_mh_put(
            set,
            (&raw const url).cast(),
            size_of::<*const u8>(),
            2,
            &mut status,
            array_host(),
        );
        if status != 0 {
            (*set)
                .keys
                .cast::<*mut u8>()
                .add(idx as usize)
                .write(xstrdup(url));
        }
        idx as i32
    }
}
unsafe fn attrs(tui: Tui, id: i32) -> HlAttrs {
    unsafe {
        let v = &*tui
            .byte_add(super::retired::attrs_host().attrs)
            .cast::<Vector<HlAttrs>>();
        if id < 0 || (id as usize) >= v.size {
            return super::render::events::DEFAULT_HL_ATTRS;
        }
        *v.items.add(id as usize)
    }
}
pub(super) unsafe extern "C" fn reovim_tui_attrs_differ(
    tui: Tui,
    id: i32,
    previous: i32,
    rgb: bool,
) -> bool {
    if id == previous {
        return false;
    }
    if id < 0 || previous < 0 {
        return true;
    }
    unsafe {
        let a = attrs(tui, id);
        let b = attrs(tui, previous);
        a.url != b.url
            || if rgb {
                a.rgb_fg_color != b.rgb_fg_color
                    || a.rgb_bg_color != b.rgb_bg_color
                    || a.rgb_ae_attr != b.rgb_ae_attr
                    || a.rgb_sp_color != b.rgb_sp_color
            } else {
                a.cterm_fg_color != b.cterm_fg_color
                    || a.cterm_bg_color != b.cterm_bg_color
                    || a.cterm_ae_attr != b.cterm_ae_attr
                    || a.cterm_ae_attr & 0x38 != 0 && a.rgb_sp_color != b.rgb_sp_color
            }
    }
}
pub(super) unsafe extern "C" fn reovim_tui_update_attrs(tui: Tui, id: i32) {
    unsafe {
        let h = super::retired::attrs_host();
        let m = super::retired::modes();
        let rgb = read::<bool>(tui, h.rgb);
        let prev = read(tui, m.attr);
        write(tui, m.attr, id);
        if !reovim_tui_attrs_differ(tui, id, prev, rgb) {
            return;
        }
        let a = attrs(tui, id);
        let bits = if rgb { a.rgb_ae_attr } else { a.cterm_ae_attr };
        let bold = bits & 2 != 0;
        let italic = bits & 4 != 0;
        let reverse = bits & 1 != 0;
        let standout = bits & 0x40 != 0;
        let strike = bits & 0x80 != 0;
        let alt = bits & 0x100 != 0;
        let dim = bits & 0x200 != 0;
        let blink = bits & 0x8000 != 0;
        let conceal = bits & 0x10000 != 0;
        let over = bits & 0x20000 != 0;
        let ul = bits & 0x38;
        let extended = !(*output::cap(tui, h.set_underline_style)).is_null();
        let underline = if extended { ul == 0x08 } else { ul != 0 };
        let style = if extended {
            match ul {
                0x10 => 3,
                0x18 => 2,
                0x20 => 4,
                0x28 => 5,
                _ => 0,
            }
        } else {
            0
        };
        let any_ul = underline || style != 0;
        if !(*output::cap(tui, h.set_attributes)).is_null() {
            if bold || dim || blink || reverse || underline || standout {
                let mut params = [Param::default(); 9];
                for (v, val) in params
                    .iter_mut()
                    .zip([standout, underline, reverse, blink, dim, bold])
                {
                    *v = Param::number(val.into());
                }
                output::reovim_tui_terminfo_print(tui, h.set_attributes, &mut params);
            } else if !read::<bool>(tui, h.default_attr) {
                ti(tui, h.exit_attribute_mode);
            }
        } else {
            if !read::<bool>(tui, h.default_attr) {
                ti(tui, h.exit_attribute_mode);
            }
            for (enabled, cap) in [
                (bold, h.enter_bold_mode),
                (underline, h.enter_underline_mode),
                (standout, h.enter_standout_mode),
                (reverse, h.enter_reverse_mode),
                (dim, h.enter_dim_mode),
                (blink, h.enter_blink_mode),
            ] {
                if enabled {
                    ti(tui, cap);
                }
            }
        }
        if italic {
            ti(tui, h.enter_italics_mode);
        }
        if alt {
            output::reovim_tui_out_len(tui, read(tui, h.enter_altfont_mode));
        }
        if strike {
            ti(tui, h.enter_strikethrough_mode);
        }
        if conceal {
            ti(tui, h.enter_secure_mode);
        }
        if over {
            out(tui, b"\x1b[53m");
        }
        if style != 0 {
            num(tui, h.set_underline_style, style, 0, 0);
        }
        if any_ul && read::<bool>(tui, m.underline) && a.rgb_sp_color != -1 {
            let c = a.rgb_sp_color;
            super::output::out_fmt(
                tui,
                format_args!(
                    "\x1b[58:2::{}:{}:{}m",
                    (c >> 16) & 255,
                    (c >> 8) & 255,
                    c & 255
                ),
            );
        }
        let clear = read::<HlAttrs>(tui, h.clear_attrs);
        let mut colors = [-1, -1];
        for (color, (direct, indexed, default, default_idx, cap_direct, cap_idx, mask)) in
            colors.iter_mut().zip([
                (
                    a.rgb_fg_color,
                    a.cterm_fg_color,
                    clear.rgb_fg_color,
                    clear.cterm_fg_color,
                    h.set_rgb_foreground,
                    h.set_a_foreground,
                    0x1000,
                ),
                (
                    a.rgb_bg_color,
                    a.cterm_bg_color,
                    clear.rgb_bg_color,
                    clear.cterm_bg_color,
                    h.set_rgb_background,
                    h.set_a_background,
                    0x800,
                ),
            ])
        {
            if rgb && bits & mask == 0 {
                *color = if direct == -1 { default } else { direct };
                if *color != -1 {
                    num(
                        tui,
                        cap_direct,
                        (*color >> 16) & 255,
                        (*color >> 8) & 255,
                        *color & 255,
                    );
                }
            } else {
                *color = i32::from(if indexed == 0 { default_idx } else { indexed }) - 1;
                if *color != -1 {
                    num(tui, cap_idx, *color, 0, 0);
                }
            }
        }
        if read::<i32>(tui, h.url) != a.url {
            if a.url >= 0 {
                let url = *(*super::retired::urls())
                    .keys
                    .cast::<*const u8>()
                    .add(a.url as usize);
                let buf = tui.byte_add(h.urlbuf).cast::<Builder>();
                (*buf).size = 0;
                let url_s = crate::logging::cstr_lossy(url);
                crate::format::output::kv_push_fmt(
                    buf.cast(),
                    format_args!(
                        "\x1b]8;id={};{url_s}\x1b\\",
                        0xe1ea0000u32.wrapping_add(a.url as u32)
                    ),
                );
                output::reovim_tui_out(tui, (*buf).items, (*buf).size);
            } else {
                out(tui, b"\x1b]8;;\x1b\\");
            }
            write(tui, h.url, a.url);
        }
        let clearable =
            !(reverse || standout || dim || blink || conceal || over || any_ul || strike);
        write(
            tui,
            h.default_attr,
            colors == [-1, -1] && !bold && !italic && clearable,
        );
        write(
            tui,
            h.can_clear_attr,
            clearable && (read::<bool>(tui, h.bce) || colors[1] == -1),
        );
    }
}
