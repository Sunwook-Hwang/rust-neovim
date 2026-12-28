//! The options of a window as a value of their own: C `winopt_T`.
//!
//! A window keeps two records of them, the options it has and the ones that new windows get. A copy
//! that stands for itself is a [`WindowOptions`].

use crate::option_text::{OptionText, StringOption};
use crate::options_consts::OptionContext;
use crate::typed_refs::{FieldOffset, LiveWindow, LiveWindowMut, WindowTag, win, win::saved};

/// How many window options remember where they were set.
const CONTEXTS: usize = 51;

/// Which of the two records of a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionRecord {
    /// The options the window has: C `w_onebuf_opt`.
    Window,
    /// The ones that new windows get from it: C `w_allbuf_opt`.
    NewWindows,
}

impl OptionRecord {
    const ALL: [Self; 2] = [Self::Window, Self::NewWindows];

    const fn place<T>(self, field: FieldOffset<WindowTag, T>) -> FieldOffset<WindowTag, T> {
        match self {
            Self::Window => field,
            Self::NewWindows => field.for_new_windows(),
        }
    }
}

macro_rules! window_options {
    (
        texts { $($text:ident = $text_field:expr,)* }
        values { $($value:ident: $type:ty = $value_field:expr,)* }
    ) => {
        /// A copy of the options of a window, of all that one window hands to another: not
        /// 'winfixheight' and its kind, 'previewwindow' and 'scroll'.
        #[derive(Clone, Debug)]
        pub struct WindowOptions {
            $(pub $text: OptionText,)*
            $(pub $value: $type,)*
        }

        impl WindowOptions {
            /// A copy of what `window` has in `record`.
            fn of(window: LiveWindow<'_>, record: OptionRecord) -> Self {
                Self {
                    $($text: window.cell(record.place($text_field)).copy_text(),)*
                    $($value: window.read(record.place($value_field)),)*
                }
            }

            /// Moves the options into `record` of `window`.
            fn put(self, window: &mut LiveWindowMut<'_>, record: OptionRecord) {
                $(window.set_text(record.place($text_field), Some(self.$text));)*
                $(window.write(record.place($value_field), self.$value);)*
            }
        }

        const TEXTS: &[FieldOffset<WindowTag, StringOption>] = &[$($text_field),*];
    };
}

window_options! {
    texts {
        breakindentopt = win::BRIOPT,
        foldcolumn = win::FOLDCOLUMN,
        eventignorewin = win::P_EIW,
        saved_foldcolumn = saved::FOLDCOLUMN,
        foldignore = win::FOLDIGNORE,
        foldmethod = win::FOLDMETHOD,
        saved_foldmethod = saved::FOLDMETHOD,
        foldexpr = win::FOLDEXPR,
        foldtext = win::FOLDTEXT,
        foldmarker = win::FOLDMARKER,
        virtualedit = win::VIRTUALEDIT,
        rightleftcmd = win::RLCMD,
        cursorlineopt = win::CURSORLINE_OPTION,
        colorcolumn = win::COLORCOLUMN,
        showbreak = win::SHOWBREAK,
        statuscolumn = win::STATUSCOLUMN,
        statusline = win::STATUSLINE,
        winbar = win::WINBAR,
        concealcursor = win::CONCEALCURSOR,
        signcolumn = win::SIGN_OPTION,
        winhighlight = win::HIGHLIGHT,
        listchars = win::LISTCHARS,
        fillchars = win::FILLCHARS,
    }
    values {
        arabic: i32 = win::ARABIC,
        breakindent: i32 = win::BREAKINDENT,
        diff: i32 = win::DIFF,
        foldenable: i32 = win::FOLDENABLE,
        saved_foldenable: i32 = saved::FOLDENABLE,
        foldlevel: i64 = win::FOLDLEVEL,
        saved_foldlevel: i64 = saved::FOLDLEVEL,
        foldminlines: i64 = win::FOLDMINLINES,
        foldnestmax: i64 = win::FOLDNESTMAX,
        linebreak: i32 = win::LINEBREAK,
        list: i32 = win::LIST,
        number: i32 = win::NUMBER,
        relativenumber: i32 = win::RELATIVENUMBER,
        virtualedit_flags: u32 = win::VIRTUAL_FLAGS,
        numberwidth: i64 = win::NUMBERWIDTH,
        lhistory: i64 = win::LHISTORY,
        rightleft: i32 = win::RIGHTLEFT,
        smoothscroll: i32 = win::SMOOTHSCROLL,
        spell: i32 = win::SPELL,
        cursorcolumn: i32 = win::CURSORCOLUMN,
        cursorline: i32 = win::CURSORLINE,
        scrollbind: i32 = win::SCROLLBIND,
        diff_saved: i32 = win::OPTION_DIFF_SAVED,
        saved_scrollbind: i32 = saved::SCROLLBIND,
        wrap: i32 = win::WRAP,
        saved_wrap: i32 = saved::WRAP,
        conceallevel: i64 = win::CONCEAL,
        cursorbind: i32 = win::CURSORBIND,
        saved_cursorbind: i32 = saved::CURSORBIND,
        sidescrolloff: i64 = win::SIDESCROLLOFF,
        scrolloff: i64 = win::SCROLLOFF,
        winblend: i64 = win::BLEND,
        wrap_flags: u32 = win::WRAP_FLAGS,
        statusline_flags: u32 = win::STATUSLINE_FLAGS,
        winbar_flags: u32 = win::WINBAR_FLAGS,
        foldexpr_flags: u32 = win::FOLDEXPR_FLAGS,
        foldtext_flags: u32 = win::FOLDTEXT_FLAGS,
        contexts: [OptionContext; CONTEXTS] = win::ALL_CONTEXTS,
    }
}

impl LiveWindow<'_> {
    /// A copy of the options in `record`.
    pub fn options(self, record: OptionRecord) -> WindowOptions {
        let mut options = WindowOptions::of(self, record);
        // Diff mode saves the two when it starts; what they hold else is of no use.
        if options.diff_saved == 0 {
            options.saved_foldcolumn = OptionText::unset();
            options.saved_foldmethod = OptionText::unset();
        }
        options
    }
}

impl LiveWindowMut<'_> {
    /// Gives `record` the values in `options`.
    pub fn set_options(&mut self, record: OptionRecord, options: WindowOptions) {
        options.put(self, record);
    }

    /// Drops the texts of all options of a window that ends.
    pub fn clear_option_texts(&mut self) {
        for record in OptionRecord::ALL {
            for &field in TEXTS {
                self.set_text(record.place(field), Some(OptionText::unset()));
            }
        }
    }

    /// An option without a text gets the empty one.
    pub fn fill_option_texts(&mut self) {
        for record in OptionRecord::ALL {
            for &field in TEXTS {
                let field = record.place(field);
                if !self.as_ref().cell(field).is_initialized() {
                    self.set_text(field, Some(OptionText::unset()));
                }
            }
        }
    }
}

const _: () = assert!(
    size_of::<[OptionContext; CONTEXTS]>() + win::ALL_CONTEXTS.offset()
        == win::OPTIONS.offset() + crate::options_consts::WINDOW_OPTIONS_SIZE
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::WindowId;

    #[test]
    fn options_go_from_one_window_to_another() {
        let (source, target) = (WindowId::alloc(), WindowId::alloc());
        let mut from = LiveWindowMut::find(source.as_ptr()).expect("a window");
        let mut to = LiveWindowMut::find(target.as_ptr()).expect("a window");
        from.fill_option_texts();
        from.set_text(win::FOLDMETHOD, Some(OptionText::copy_of(b"marker")));
        from.set_text(saved::FOLDMETHOD, Some(OptionText::copy_of(b"expr")));
        from.write(win::NUMBERWIDTH, 7);
        from.write(win::FIXWIDTH, 1);

        to.set_options(
            OptionRecord::Window,
            from.as_ref().options(OptionRecord::Window),
        );
        assert_eq!(to.read_cstr_bytes(win::FOLDMETHOD), b"marker");
        assert_eq!(to.read_cstr_bytes(saved::FOLDMETHOD), b"");
        assert_eq!(to.read(win::NUMBERWIDTH), 7);
        assert_eq!(to.read(win::FIXWIDTH), 0);

        from.write(win::OPTION_DIFF_SAVED, 1);
        let kept = from.as_ref().options(OptionRecord::Window);
        from.clear_option_texts();
        assert_eq!(from.read_cstr_bytes(win::FOLDMETHOD), b"");
        to.set_options(OptionRecord::NewWindows, kept);
        assert_eq!(to.read_cstr_bytes(saved::FOLDMETHOD), b"");
        assert_eq!(
            to.read_cstr_bytes(saved::FOLDMETHOD.for_new_windows()),
            b"expr"
        );
        to.clear_option_texts();
        source.free();
        target.free();
    }
}
