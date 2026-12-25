//! Where buffers and windows keep the options they have for themselves.

use core::sync::atomic::AtomicU32;

use crate::options::option_field::{LocalVariable, OptionField, Unset, flag_word, for_new_windows};
use crate::options::{VimOption, ids};
use reovim_base::typed_refs::{
    BufferTag, FieldOffset, LiveBuffer, LiveWindow, WindowTag, buf, synblock, win,
};

/// One entry for each option, [`LocalVariable::None`] for the options that are only global.
pub(crate) static LOCAL_VARIABLES: [LocalVariable; ids::K_OPT_COUNT] = {
    let mut t = [LocalVariable::None; ids::K_OPT_COUNT];
    t[ids::K_OPT_ARABIC as usize] =
        LocalVariable::Window(OptionField::boolean(win::ARABIC), Unset::Never);
    t[ids::K_OPT_AUTOCOMPLETE as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::AUTOCOMPLETE), Unset::Negative);
    t[ids::K_OPT_AUTOINDENT as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::AUTOINDENT), Unset::Never);
    t[ids::K_OPT_AUTOREAD as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::AUTOREAD), Unset::Negative);
    t[ids::K_OPT_BACKUPCOPY as usize] =
        LocalVariable::Buffer(OptionField::text(buf::BACKUPCOPY), Unset::EmptyText);
    t[ids::K_OPT_BINARY as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::BINARY), Unset::Never);
    t[ids::K_OPT_BOMB as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::BOMB), Unset::Never);
    t[ids::K_OPT_BREAKINDENT as usize] =
        LocalVariable::Window(OptionField::boolean(win::BREAKINDENT), Unset::Never);
    t[ids::K_OPT_BREAKINDENTOPT as usize] =
        LocalVariable::Window(OptionField::text(win::BRIOPT), Unset::Never);
    t[ids::K_OPT_BUFHIDDEN as usize] =
        LocalVariable::Buffer(OptionField::text(buf::HIDDEN), Unset::Never);
    t[ids::K_OPT_BUFLISTED as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::LISTED), Unset::Never);
    t[ids::K_OPT_BUFTYPE as usize] =
        LocalVariable::Buffer(OptionField::text(buf::TYPE), Unset::Never);
    t[ids::K_OPT_BUSY as usize] =
        LocalVariable::Buffer(OptionField::number(buf::BUSY), Unset::Never);
    t[ids::K_OPT_CHANNEL as usize] =
        LocalVariable::Buffer(OptionField::number(buf::CHANNEL), Unset::Never);
    t[ids::K_OPT_CINDENT as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::CINDENT), Unset::Never);
    t[ids::K_OPT_CINKEYS as usize] =
        LocalVariable::Buffer(OptionField::text(buf::CINKEYS), Unset::Never);
    t[ids::K_OPT_CINOPTIONS as usize] =
        LocalVariable::Buffer(OptionField::text(buf::CINOPTIONS), Unset::Never);
    t[ids::K_OPT_CINSCOPEDECLS as usize] =
        LocalVariable::Buffer(OptionField::text(buf::CINSCOPEDECLS), Unset::Never);
    t[ids::K_OPT_CINWORDS as usize] =
        LocalVariable::Buffer(OptionField::text(buf::CINWORDS), Unset::Never);
    t[ids::K_OPT_COLORCOLUMN as usize] =
        LocalVariable::Window(OptionField::text(win::COLORCOLUMN), Unset::Never);
    t[ids::K_OPT_COMMENTS as usize] =
        LocalVariable::Buffer(OptionField::text(buf::COMMENTS), Unset::Never);
    t[ids::K_OPT_COMMENTSTRING as usize] =
        LocalVariable::Buffer(OptionField::text(buf::COMMENTSTRING), Unset::Never);
    t[ids::K_OPT_COMPLETE as usize] =
        LocalVariable::Buffer(OptionField::text(buf::COMPLETE_TEXT), Unset::Never);
    t[ids::K_OPT_COMPLETEFUNC as usize] =
        LocalVariable::Buffer(OptionField::text(buf::COMPLETEFUNC), Unset::Never);
    t[ids::K_OPT_COMPLETEOPT as usize] =
        LocalVariable::Buffer(OptionField::text(buf::COMPLETE), Unset::EmptyText);
    t[ids::K_OPT_CONCEALCURSOR as usize] =
        LocalVariable::Window(OptionField::text(win::CONCEALCURSOR), Unset::Never);
    t[ids::K_OPT_CONCEALLEVEL as usize] =
        LocalVariable::Window(OptionField::number(win::CONCEAL), Unset::Never);
    t[ids::K_OPT_COPYINDENT as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::COPYINDENT), Unset::Never);
    t[ids::K_OPT_CURSORBIND as usize] =
        LocalVariable::Window(OptionField::boolean(win::CURSORBIND), Unset::Never);
    t[ids::K_OPT_CURSORCOLUMN as usize] =
        LocalVariable::Window(OptionField::boolean(win::CURSORCOLUMN), Unset::Never);
    t[ids::K_OPT_CURSORLINE as usize] =
        LocalVariable::Window(OptionField::boolean(win::CURSORLINE), Unset::Never);
    t[ids::K_OPT_CURSORLINEOPT as usize] =
        LocalVariable::Window(OptionField::text(win::CURSORLINE_OPTION), Unset::Never);
    t[ids::K_OPT_DEFINE as usize] =
        LocalVariable::Buffer(OptionField::text(buf::DEFINE), Unset::EmptyText);
    t[ids::K_OPT_DICTIONARY as usize] =
        LocalVariable::Buffer(OptionField::text(buf::DICTIONARY), Unset::EmptyText);
    t[ids::K_OPT_DIFF as usize] =
        LocalVariable::Window(OptionField::boolean(win::DIFF), Unset::Never);
    t[ids::K_OPT_DIFFANCHORS as usize] =
        LocalVariable::Buffer(OptionField::text(buf::DIFFANCHORS), Unset::EmptyText);
    t[ids::K_OPT_ENDOFFILE as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::EOF), Unset::Never);
    t[ids::K_OPT_ENDOFLINE as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::EOL), Unset::Never);
    t[ids::K_OPT_EQUALPRG as usize] =
        LocalVariable::Buffer(OptionField::text(buf::EQUAL_PROGRAM), Unset::EmptyText);
    t[ids::K_OPT_ERRORFORMAT as usize] =
        LocalVariable::Buffer(OptionField::text(buf::ERRORFORMAT), Unset::EmptyText);
    t[ids::K_OPT_EVENTIGNOREWIN as usize] =
        LocalVariable::Window(OptionField::text(win::P_EIW), Unset::Never);
    t[ids::K_OPT_EXPANDTAB as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::EXPANDTAB), Unset::Never);
    t[ids::K_OPT_FILEENCODING as usize] =
        LocalVariable::Buffer(OptionField::text(buf::FILEENCODING), Unset::Never);
    t[ids::K_OPT_FILEFORMAT as usize] =
        LocalVariable::Buffer(OptionField::text(buf::FILEFORMAT), Unset::Never);
    t[ids::K_OPT_FILETYPE as usize] =
        LocalVariable::Buffer(OptionField::text(buf::FILETYPE), Unset::Never);
    t[ids::K_OPT_FILLCHARS as usize] =
        LocalVariable::Window(OptionField::text(win::FILLCHARS), Unset::EmptyText);
    t[ids::K_OPT_FINDFUNC as usize] =
        LocalVariable::Buffer(OptionField::text(buf::FIND_FUNCTION), Unset::EmptyText);
    t[ids::K_OPT_FIXENDOFLINE as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::FIXEOL), Unset::Never);
    t[ids::K_OPT_FOLDCOLUMN as usize] =
        LocalVariable::Window(OptionField::text(win::FOLDCOLUMN), Unset::Never);
    t[ids::K_OPT_FOLDENABLE as usize] =
        LocalVariable::Window(OptionField::boolean(win::FOLDENABLE), Unset::Never);
    t[ids::K_OPT_FOLDEXPR as usize] =
        LocalVariable::Window(OptionField::text(win::FOLDEXPR), Unset::Never);
    t[ids::K_OPT_FOLDIGNORE as usize] =
        LocalVariable::Window(OptionField::text(win::FOLDIGNORE), Unset::Never);
    t[ids::K_OPT_FOLDLEVEL as usize] =
        LocalVariable::Window(OptionField::number(win::FOLDLEVEL), Unset::Never);
    t[ids::K_OPT_FOLDMARKER as usize] =
        LocalVariable::Window(OptionField::text(win::FOLDMARKER), Unset::Never);
    t[ids::K_OPT_FOLDMETHOD as usize] =
        LocalVariable::Window(OptionField::text(win::FOLDMETHOD), Unset::Never);
    t[ids::K_OPT_FOLDMINLINES as usize] =
        LocalVariable::Window(OptionField::number(win::FOLDMINLINES), Unset::Never);
    t[ids::K_OPT_FOLDNESTMAX as usize] =
        LocalVariable::Window(OptionField::number(win::FOLDNESTMAX), Unset::Never);
    t[ids::K_OPT_FOLDTEXT as usize] =
        LocalVariable::Window(OptionField::text(win::FOLDTEXT), Unset::Never);
    t[ids::K_OPT_FORMATEXPR as usize] =
        LocalVariable::Buffer(OptionField::text(buf::FORMATEXPR), Unset::Never);
    t[ids::K_OPT_FORMATLISTPAT as usize] =
        LocalVariable::Buffer(OptionField::text(buf::FORMATLIST), Unset::Never);
    t[ids::K_OPT_FORMATOPTIONS as usize] =
        LocalVariable::Buffer(OptionField::text(buf::FORMATOPTIONS), Unset::Never);
    t[ids::K_OPT_FORMATPRG as usize] =
        LocalVariable::Buffer(OptionField::text(buf::FORMATPRG), Unset::EmptyText);
    t[ids::K_OPT_FSYNC as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::FSYNC), Unset::Negative);
    t[ids::K_OPT_GREPFORMAT as usize] =
        LocalVariable::Buffer(OptionField::text(buf::GREPFORMAT), Unset::EmptyText);
    t[ids::K_OPT_GREPPRG as usize] =
        LocalVariable::Buffer(OptionField::text(buf::GREPPRG), Unset::EmptyText);
    t[ids::K_OPT_IMINSERT as usize] =
        LocalVariable::Buffer(OptionField::number(buf::INSERT_MODE), Unset::Never);
    t[ids::K_OPT_IMSEARCH as usize] =
        LocalVariable::Buffer(OptionField::number(buf::SEARCH_MODE), Unset::Never);
    t[ids::K_OPT_INCLUDE as usize] =
        LocalVariable::Buffer(OptionField::text(buf::INCLUDE), Unset::EmptyText);
    t[ids::K_OPT_INCLUDEEXPR as usize] =
        LocalVariable::Buffer(OptionField::text(buf::INCLUDEEXPR), Unset::Never);
    t[ids::K_OPT_INDENTEXPR as usize] =
        LocalVariable::Buffer(OptionField::text(buf::INDENTEXPR), Unset::Never);
    t[ids::K_OPT_INDENTKEYS as usize] =
        LocalVariable::Buffer(OptionField::text(buf::INDENTKEYS), Unset::Never);
    t[ids::K_OPT_INFERCASE as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::INFERCASE), Unset::Never);
    t[ids::K_OPT_ISKEYWORD as usize] =
        LocalVariable::Buffer(OptionField::text(buf::ISKEYWORD), Unset::Never);
    t[ids::K_OPT_KEYMAP as usize] =
        LocalVariable::Buffer(OptionField::text(buf::KEYMAP), Unset::Never);
    t[ids::K_OPT_KEYWORDPRG as usize] =
        LocalVariable::Buffer(OptionField::text(buf::KEYWORD_PROGRAM), Unset::EmptyText);
    t[ids::K_OPT_LHISTORY as usize] =
        LocalVariable::Window(OptionField::number(win::LHISTORY), Unset::Never);
    t[ids::K_OPT_LINEBREAK as usize] =
        LocalVariable::Window(OptionField::boolean(win::LINEBREAK), Unset::Never);
    t[ids::K_OPT_LISP as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::LISP), Unset::Never);
    t[ids::K_OPT_LISPOPTIONS as usize] =
        LocalVariable::Buffer(OptionField::text(buf::LISPOPTIONS), Unset::Never);
    t[ids::K_OPT_LISPWORDS as usize] =
        LocalVariable::Buffer(OptionField::text(buf::LISPWORDS), Unset::EmptyText);
    t[ids::K_OPT_LIST as usize] =
        LocalVariable::Window(OptionField::boolean(win::LIST), Unset::Never);
    t[ids::K_OPT_LISTCHARS as usize] =
        LocalVariable::Window(OptionField::text(win::LISTCHARS), Unset::EmptyText);
    t[ids::K_OPT_MAKEENCODING as usize] =
        LocalVariable::Buffer(OptionField::text(buf::MAKEENCODING), Unset::EmptyText);
    t[ids::K_OPT_MAKEPRG as usize] =
        LocalVariable::Buffer(OptionField::text(buf::MAKEPRG), Unset::EmptyText);
    t[ids::K_OPT_MATCHPAIRS as usize] =
        LocalVariable::Buffer(OptionField::text(buf::MATCHPAIRS), Unset::Never);
    t[ids::K_OPT_MODELINE as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::MODELINE), Unset::Never);
    t[ids::K_OPT_MODIFIABLE as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::MODIFIABLE), Unset::Never);
    t[ids::K_OPT_MODIFIED as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::CHANGED), Unset::Never);
    t[ids::K_OPT_NRFORMATS as usize] =
        LocalVariable::Buffer(OptionField::text(buf::NRFORMATS), Unset::Never);
    t[ids::K_OPT_NUMBER as usize] =
        LocalVariable::Window(OptionField::boolean(win::NUMBER), Unset::Never);
    t[ids::K_OPT_NUMBERWIDTH as usize] =
        LocalVariable::Window(OptionField::number(win::NUMBERWIDTH), Unset::Never);
    t[ids::K_OPT_OMNIFUNC as usize] =
        LocalVariable::Buffer(OptionField::text(buf::OMNIFUNC), Unset::Never);
    t[ids::K_OPT_PATH as usize] =
        LocalVariable::Buffer(OptionField::text(buf::PATH), Unset::EmptyText);
    t[ids::K_OPT_PRESERVEINDENT as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::PRESERVEINDENT), Unset::Never);
    t[ids::K_OPT_PREVIEWWINDOW as usize] =
        LocalVariable::Window(OptionField::boolean(win::PREVIEW), Unset::Never);
    t[ids::K_OPT_QUOTEESCAPE as usize] =
        LocalVariable::Buffer(OptionField::text(buf::QUOTEESCAPE), Unset::Never);
    t[ids::K_OPT_READONLY as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::READONLY), Unset::Never);
    t[ids::K_OPT_RELATIVENUMBER as usize] =
        LocalVariable::Window(OptionField::boolean(win::RELATIVENUMBER), Unset::Never);
    t[ids::K_OPT_RIGHTLEFT as usize] =
        LocalVariable::Window(OptionField::boolean(win::RIGHTLEFT), Unset::Never);
    t[ids::K_OPT_RIGHTLEFTCMD as usize] =
        LocalVariable::Window(OptionField::text(win::RLCMD), Unset::Never);
    t[ids::K_OPT_SCROLL as usize] =
        LocalVariable::Window(OptionField::number(win::SCROLL), Unset::Never);
    t[ids::K_OPT_SCROLLBACK as usize] =
        LocalVariable::Buffer(OptionField::number(buf::SCROLLBACK), Unset::Never);
    t[ids::K_OPT_SCROLLBIND as usize] =
        LocalVariable::Window(OptionField::boolean(win::SCROLLBIND), Unset::Never);
    t[ids::K_OPT_SCROLLOFF as usize] =
        LocalVariable::Window(OptionField::number(win::SCROLLOFF), Unset::Negative);
    t[ids::K_OPT_SHIFTWIDTH as usize] =
        LocalVariable::Buffer(OptionField::number(buf::SHIFTWIDTH), Unset::Never);
    t[ids::K_OPT_SHOWBREAK as usize] =
        LocalVariable::Window(OptionField::text(win::SHOWBREAK), Unset::EmptyText);
    t[ids::K_OPT_SIDESCROLLOFF as usize] =
        LocalVariable::Window(OptionField::number(win::SIDESCROLLOFF), Unset::Negative);
    t[ids::K_OPT_SIGNCOLUMN as usize] =
        LocalVariable::Window(OptionField::text(win::SIGN_OPTION), Unset::Never);
    t[ids::K_OPT_SMARTINDENT as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::SMARTINDENT), Unset::Never);
    t[ids::K_OPT_SMOOTHSCROLL as usize] =
        LocalVariable::Window(OptionField::boolean(win::SMOOTHSCROLL), Unset::Never);
    t[ids::K_OPT_SOFTTABSTOP as usize] =
        LocalVariable::Buffer(OptionField::number(buf::SOFT_TABSTOP), Unset::Never);
    t[ids::K_OPT_SPELL as usize] =
        LocalVariable::Window(OptionField::boolean(win::SPELL), Unset::Never);
    t[ids::K_OPT_SPELLCAPCHECK as usize] =
        LocalVariable::Syntax(OptionField::text(synblock::CAP_PATTERN));
    t[ids::K_OPT_SPELLFILE as usize] =
        LocalVariable::Syntax(OptionField::text(synblock::SPELL_FILE));
    t[ids::K_OPT_SPELLLANG as usize] =
        LocalVariable::Syntax(OptionField::text(synblock::SPELL_LANGUAGE));
    t[ids::K_OPT_SPELLOPTIONS as usize] =
        LocalVariable::Syntax(OptionField::text(synblock::SPELLOPTIONS));
    t[ids::K_OPT_STATUSCOLUMN as usize] =
        LocalVariable::Window(OptionField::text(win::STATUSCOLUMN), Unset::Never);
    t[ids::K_OPT_STATUSLINE as usize] =
        LocalVariable::Window(OptionField::text(win::STATUSLINE), Unset::EmptyText);
    t[ids::K_OPT_SUFFIXESADD as usize] =
        LocalVariable::Buffer(OptionField::text(buf::SUFFIXESADD), Unset::Never);
    t[ids::K_OPT_SWAPFILE as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::SWAPFILE), Unset::Never);
    t[ids::K_OPT_SYNMAXCOL as usize] =
        LocalVariable::Buffer(OptionField::number(buf::SYNMAXCOL), Unset::Never);
    t[ids::K_OPT_SYNTAX as usize] =
        LocalVariable::Buffer(OptionField::text(buf::SYNTAX_OPTION), Unset::Never);
    t[ids::K_OPT_TABSTOP as usize] =
        LocalVariable::Buffer(OptionField::number(buf::TABSTOP_VALUE), Unset::Never);
    t[ids::K_OPT_TAGCASE as usize] =
        LocalVariable::Buffer(OptionField::text(buf::TAGCASE), Unset::EmptyText);
    t[ids::K_OPT_TAGFUNC as usize] =
        LocalVariable::Buffer(OptionField::text(buf::TAGFUNC), Unset::Never);
    t[ids::K_OPT_TAGS as usize] =
        LocalVariable::Buffer(OptionField::text(buf::TAGS), Unset::EmptyText);
    t[ids::K_OPT_TEXTWIDTH as usize] =
        LocalVariable::Buffer(OptionField::number(buf::TEXTWIDTH), Unset::Never);
    t[ids::K_OPT_THESAURUS as usize] =
        LocalVariable::Buffer(OptionField::text(buf::THESAURUS), Unset::EmptyText);
    t[ids::K_OPT_THESAURUSFUNC as usize] =
        LocalVariable::Buffer(OptionField::text(buf::THESAURUSFUNC), Unset::EmptyText);
    t[ids::K_OPT_UNDOFILE as usize] =
        LocalVariable::Buffer(OptionField::boolean(buf::UNDOFILE), Unset::Never);
    t[ids::K_OPT_UNDOLEVELS as usize] =
        LocalVariable::Buffer(OptionField::number(buf::UNDOLEVELS), Unset::NoUndolevel);
    t[ids::K_OPT_VARSOFTTABSTOP as usize] =
        LocalVariable::Buffer(OptionField::text(buf::SOFT_TABSTOP_TEXT), Unset::Never);
    t[ids::K_OPT_VARTABSTOP as usize] =
        LocalVariable::Buffer(OptionField::text(buf::TABSTOP_TEXT), Unset::Never);
    t[ids::K_OPT_VIRTUALEDIT as usize] =
        LocalVariable::Window(OptionField::text(win::VIRTUALEDIT), Unset::EmptyText);
    t[ids::K_OPT_WINBAR as usize] =
        LocalVariable::Window(OptionField::text(win::WINBAR), Unset::EmptyText);
    t[ids::K_OPT_WINBLEND as usize] =
        LocalVariable::Window(OptionField::number(win::BLEND), Unset::Never);
    t[ids::K_OPT_WINFIXBUF as usize] =
        LocalVariable::Window(OptionField::boolean(win::FIXBUF), Unset::Never);
    t[ids::K_OPT_WINFIXHEIGHT as usize] =
        LocalVariable::Window(OptionField::boolean(win::FIXHEIGHT), Unset::Never);
    t[ids::K_OPT_WINFIXWIDTH as usize] =
        LocalVariable::Window(OptionField::boolean(win::FIXWIDTH), Unset::Never);
    t[ids::K_OPT_WINHIGHLIGHT as usize] =
        LocalVariable::Window(OptionField::text(win::HIGHLIGHT), Unset::Never);
    t[ids::K_OPT_WRAP as usize] =
        LocalVariable::Window(OptionField::boolean(win::WRAP), Unset::Never);
    t[ids::K_OPT_WRAPMARGIN as usize] =
        LocalVariable::Buffer(OptionField::number(buf::WRAPMARGIN), Unset::Never);
    t
};

/// The flags of an option whose text is evaluated: each window or buffer remembers whether its own
/// value came from a modeline or the sandbox.
enum LocalFlags {
    Buffer(FieldOffset<BufferTag, u32>),
    /// `both` for an option that also has a value for new windows, with flags of its own.
    Window {
        field: FieldOffset<WindowTag, u32>,
        both: bool,
    },
}

const fn local_flags(index: i32) -> Option<LocalFlags> {
    let (field, both) = match index {
        ids::K_OPT_FORMATEXPR => return Some(LocalFlags::Buffer(buf::FORMATEXPR_FLAGS)),
        ids::K_OPT_INCLUDEEXPR => return Some(LocalFlags::Buffer(buf::INCLUDEEXPR_FLAGS)),
        ids::K_OPT_INDENTEXPR => return Some(LocalFlags::Buffer(buf::INDENTEXPR_FLAGS)),
        ids::K_OPT_STATUSLINE => (win::STATUSLINE_FLAGS, false),
        ids::K_OPT_WINBAR => (win::WINBAR_FLAGS, false),
        ids::K_OPT_WRAP => (win::WRAP_FLAGS, true),
        ids::K_OPT_FOLDEXPR => (win::FOLDEXPR_FLAGS, true),
        ids::K_OPT_FOLDTEXT => (win::FOLDTEXT_FLAGS, true),
        _ => return None,
    };
    Some(LocalFlags::Window { field, both })
}

/// The word with the "set from an insecure place" bit of the value that `scope` (the flags of
/// `:set`) means in `window`.
pub(crate) fn insecure_word<'a>(
    window: Option<LiveWindow<'a>>,
    option: &'static VimOption,
    scope: i32,
) -> &'a AtomicU32 {
    let local = scope & 2 != 0;
    let word = window.and_then(|window| match local_flags(option.index)? {
        LocalFlags::Buffer(field) if local => {
            let buffer: LiveBuffer<'a> = window.read_linked(win::BUFFER)?;
            Some(flag_word(buffer, field))
        }
        LocalFlags::Window { field, .. } if local => Some(flag_word(window, field)),
        LocalFlags::Window { field, both: true } => Some(flag_word(window, for_new_windows(field))),
        _ => None,
    });
    word.unwrap_or(&option.flags)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::lifecycle::reovim_get_option as get_option_row;

    #[test]
    fn each_field_has_the_type_of_its_option() {
        for (index, local) in LOCAL_VARIABLES.iter().enumerate() {
            let option = get_option_row(index as i32);
            if let Some(kind) = local.kind() {
                assert_eq!(kind, option.kind(), "{:?}", option.name);
            }
            let owned = matches!(local, LocalVariable::None);
            assert_eq!(
                owned,
                option.scopes == 1 || option.is_hidden(),
                "{:?}",
                option.name
            );
        }
    }

    #[test]
    fn a_value_can_be_unset_only_where_a_global_one_counts_then() {
        for (index, local) in LOCAL_VARIABLES.iter().enumerate() {
            let option = get_option_row(index as i32);
            if option.is_hidden() {
                continue;
            }
            let can_be_unset = match local {
                LocalVariable::Buffer(_, unset) | LocalVariable::Window(_, unset) => {
                    *unset != Unset::Never
                }
                LocalVariable::None | LocalVariable::Syntax(_) => false,
            };
            // The local 'tagfunc' counts even when it is empty.
            let expected = option.is_global_local() && index as i32 != ids::K_OPT_TAGFUNC;
            assert_eq!(can_be_unset, expected, "{:?}", option.name);
        }
    }
}
