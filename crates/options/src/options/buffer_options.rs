//! The options of a buffer that follow the global ones: when the buffer gets its options, and when
//! 'binary' or 'paste' is switched.
use super::*;
use crate::options::option_field::{copy_value, give_zero};
use crate::typed_refs::BufferTag;
use core::sync::atomic::AtomicBool;
use reovim_base::option_values as global;
use reovim_base::options_consts::OptionContext;
use reovim_base::typed_refs::{BoolField, NumberField};

/// Flags of [`reovim_buf_copy_options`]: the buffer is about to be entered.
const ENTER: i32 = 1;
/// Copy also where 'cpoptions' and the state of the buffer say not to.
const ALWAYS: i32 = 2;
/// Leave the options that a help buffer has for itself alone.
const NOHELP: i32 = 4;
/// `KEYMAP_INIT`: the keymap of the buffer has to be loaded.
const KEYMAP_INIT: i16 = 1;

/// The options that a buffer takes from the global value, with the place they were set at.
const TAKEN: [i32; 48] = [
    ids::K_OPT_AUTOINDENT,
    ids::K_OPT_SHIFTWIDTH,
    ids::K_OPT_SCROLLBACK,
    ids::K_OPT_TEXTWIDTH,
    ids::K_OPT_WRAPMARGIN,
    ids::K_OPT_BINARY,
    ids::K_OPT_BOMB,
    ids::K_OPT_EXPANDTAB,
    ids::K_OPT_FIXENDOFLINE,
    ids::K_OPT_MODELINE,
    ids::K_OPT_INFERCASE,
    ids::K_OPT_COMPLETE,
    ids::K_OPT_COMPLETEFUNC,
    ids::K_OPT_OMNIFUNC,
    ids::K_OPT_TAGFUNC,
    ids::K_OPT_SOFTTABSTOP,
    ids::K_OPT_VARSOFTTABSTOP,
    ids::K_OPT_COMMENTS,
    ids::K_OPT_COMMENTSTRING,
    ids::K_OPT_FORMATOPTIONS,
    ids::K_OPT_FORMATLISTPAT,
    ids::K_OPT_NRFORMATS,
    ids::K_OPT_MATCHPAIRS,
    ids::K_OPT_SMARTINDENT,
    ids::K_OPT_COPYINDENT,
    ids::K_OPT_CINDENT,
    ids::K_OPT_CINKEYS,
    ids::K_OPT_CINOPTIONS,
    ids::K_OPT_CINSCOPEDECLS,
    ids::K_OPT_LISPOPTIONS,
    ids::K_OPT_PRESERVEINDENT,
    ids::K_OPT_CINWORDS,
    ids::K_OPT_LISP,
    ids::K_OPT_SYNMAXCOL,
    ids::K_OPT_SPELLCAPCHECK,
    ids::K_OPT_SPELLFILE,
    ids::K_OPT_SPELLLANG,
    ids::K_OPT_SPELLOPTIONS,
    ids::K_OPT_INDENTEXPR,
    ids::K_OPT_INDENTKEYS,
    ids::K_OPT_FORMATEXPR,
    ids::K_OPT_SUFFIXESADD,
    ids::K_OPT_KEYMAP,
    ids::K_OPT_IMINSERT,
    ids::K_OPT_IMSEARCH,
    ids::K_OPT_INCLUDEEXPR,
    ids::K_OPT_QUOTEESCAPE,
    ids::K_OPT_UNDOFILE,
];

/// An option that 'binary' or 'paste' sets to zero, and where its value stays meanwhile.
struct Suspended {
    local: OptionField<BufferTag>,
    saved: OptionField<BufferTag>,
    global: OptionSlot<'static>,
    saved_global: OptionSlot<'static>,
}

impl Suspended {
    const fn boolean(
        local: BoolField<BufferTag>,
        saved: BoolField<BufferTag>,
        global: &'static BoolOption,
        saved_global: &'static BoolOption,
    ) -> Self {
        Self {
            local: OptionField::boolean(local),
            saved: OptionField::boolean(saved),
            global: OptionSlot::Boolean(global),
            saved_global: OptionSlot::Boolean(saved_global),
        }
    }
    const fn number(
        local: NumberField<BufferTag>,
        saved: NumberField<BufferTag>,
        global: &'static NumberOption,
        saved_global: &'static NumberOption,
    ) -> Self {
        Self {
            local: OptionField::number(local),
            saved: OptionField::number(saved),
            global: OptionSlot::Number(global),
            saved_global: OptionSlot::Number(saved_global),
        }
    }

    fn save_local(&self, buffer: LiveBuffer<'_>) {
        copy_value(self.local.of(buffer), self.saved.of(buffer));
    }
    fn clear_local(&self, buffer: LiveBuffer<'_>) {
        give_zero(self.local.of(buffer));
    }
    fn restore_local(&self, buffer: LiveBuffer<'_>) {
        copy_value(self.saved.of(buffer), self.local.of(buffer));
    }
    fn save_global(&self) {
        copy_value(self.global, self.saved_global);
    }
    fn clear_global(&self) {
        give_zero(self.global);
    }
    fn restore_global(&self) {
        copy_value(self.saved_global, self.global);
    }
}

static TEXTWIDTH_NOBIN: NumberOption = NumberOption::new();
static WRAPMARGIN_NOBIN: NumberOption = NumberOption::new();
static MODELINE_NOBIN: BoolOption = BoolOption::new();
static EXPANDTAB_NOBIN: BoolOption = BoolOption::new();
static BINARY_FIELDS: [Suspended; 4] = [
    Suspended::number(
        buf::TEXTWIDTH,
        buf::TEXTWIDTH_NOBIN,
        &global::TEXTWIDTH,
        &TEXTWIDTH_NOBIN,
    ),
    Suspended::number(
        buf::WRAPMARGIN,
        buf::WRAPMARGIN_NOBIN,
        &global::WRAPMARGIN,
        &WRAPMARGIN_NOBIN,
    ),
    Suspended::boolean(
        buf::MODELINE,
        buf::MODELINE_NOBIN,
        &global::MODELINE,
        &MODELINE_NOBIN,
    ),
    Suspended::boolean(
        buf::EXPANDTAB,
        buf::EXPANDTAB_NOBIN,
        &global::EXPANDTAB,
        &EXPANDTAB_NOBIN,
    ),
];
const SET_WITH_BINARY: [i32; 4] = [
    ids::K_OPT_TEXTWIDTH,
    ids::K_OPT_WRAPMARGIN,
    ids::K_OPT_MODELINE,
    ids::K_OPT_EXPANDTAB,
];

static AUTOINDENT_NOPASTE: BoolOption = BoolOption::new();
static EXPANDTAB_NOPASTE: BoolOption = BoolOption::new();
static SOFTTABSTOP_NOPASTE: NumberOption = NumberOption::new();
static TEXTWIDTH_NOPASTE: NumberOption = NumberOption::new();
static WRAPMARGIN_NOPASTE: NumberOption = NumberOption::new();
/// Not initialized while 'varsofttabstop' was empty.
static VARSOFTTABSTOP_NOPASTE: StringOption = StringOption::new();
static PASTE_FIELDS: [Suspended; 5] = [
    Suspended::number(
        buf::TEXTWIDTH,
        buf::TEXTWIDTH_NOPASTE,
        &global::TEXTWIDTH,
        &TEXTWIDTH_NOPASTE,
    ),
    Suspended::number(
        buf::WRAPMARGIN,
        buf::WRAPMARGIN_NOPASTE,
        &global::WRAPMARGIN,
        &WRAPMARGIN_NOPASTE,
    ),
    Suspended::number(
        buf::SOFT_TABSTOP,
        buf::SOFT_TABSTOP_NOPASTE,
        &global::SOFTTABSTOP,
        &SOFTTABSTOP_NOPASTE,
    ),
    Suspended::boolean(
        buf::AUTOINDENT,
        buf::AUTOINDENT_NOPASTE,
        &global::AUTOINDENT,
        &AUTOINDENT_NOPASTE,
    ),
    Suspended::boolean(
        buf::EXPANDTAB,
        buf::EXPANDTAB_NOPASTE,
        &global::EXPANDTAB,
        &EXPANDTAB_NOPASTE,
    ),
];
const SET_WITH_PASTE: [i32; 10] = [
    ids::K_OPT_AUTOINDENT,
    ids::K_OPT_EXPANDTAB,
    ids::K_OPT_RULER,
    ids::K_OPT_SHOWMATCH,
    ids::K_OPT_SMARTTAB,
    ids::K_OPT_SOFTTABSTOP,
    ids::K_OPT_TEXTWIDTH,
    ids::K_OPT_WRAPMARGIN,
    ids::K_OPT_REVINS,
    ids::K_OPT_VARSOFTTABSTOP,
];

/// The value of the option `index` that belongs to `buffer`.
fn local_slot(buffer: LiveBuffer<'_>, index: i32) -> Option<OptionSlot<'_>> {
    match LOCAL_VARIABLES[index as usize] {
        LocalVariable::Buffer(field, _) => Some(field.of(buffer)),
        LocalVariable::Syntax(field) => Some(field.of(buffer.sub_ref(buf::SYNBLOCK))),
        LocalVariable::None | LocalVariable::Window(..) => None,
    }
}

/// Gives `buffer` the global value of the option `index`, and the place where that was set.
fn take_global(buffer: &mut LiveBufferMut<'_>, index: i32) {
    let option = lifecycle::reovim_get_option(index);
    let (Some(from), Some(to)) = (option.global_slot(), local_slot(buffer.as_ref(), index)) else {
        unreachable!(
            "'{}' has no global and local value",
            option.name.to_string_lossy()
        );
    };
    copy_value(from, to);
    let context = buf::SCRIPT_CONTEXTS.element(option.scope_indices[2] as usize);
    buffer.write(context, option.context.get());
}

/// Gives the text options of `buffer` that have no value yet the empty one.
pub fn fill_buffer_texts(buffer: &mut LiveBufferMut<'_>) {
    let live = buffer.as_ref();
    let texts = (0..OPTION_COUNT as i32)
        .filter_map(|index| local_slot(live, index)?.text())
        .chain([live.sub_ref(buf::SYNBLOCK).cell(synblock::ISKEYWORD)]);
    for text in texts {
        if !text.is_initialized() {
            drop(text.exchange(Some(OptionText::unset())));
        }
    }
    crate::upcalls_l5_edit::reovim_upcall_l5e_ci_parse_cino(buffer);
}

/// Gives `buffer` the widths of the global 'vartabstop'. Its own ones are gone already.
fn copy_buffer_tabstops(buffer: &mut LiveBufferMut<'_>) {
    let vartabstop = global::VARTABSTOP.read();
    let columns = if vartabstop.to_bytes().is_empty() {
        None
    } else {
        crate::upcalls_l3::reovim_upcall_l3_parse_tabstops(&vartabstop)
    };
    drop(buffer.replace(buf::TABSTOPS, columns.unwrap_or_default()));
}

/// Whether `buf_copy_options()` gives a buffer the global values: always for a buffer without
/// values, unless 'cpoptions' has "s" and it is not entered, and at every entry when it has "S".
fn copies_buffer_options(initialized: bool, entering: bool) -> bool {
    let cpoptions = &global::CPOPTIONS;
    if entering {
        !initialized || cpoptions.has_flag(b'S')
    } else {
        !initialized && !cpoptions.has_flag(b's')
    }
}

/// `buf_copy_options()`: gives `buffer` its options, when it needs them.
pub fn reovim_buf_copy_options(buffer: &mut LiveBufferMut<'_>, flags: i32) {
    let mut took_keywords = false;
    // The first buffer is made before the options have their defaults.
    if global::CPOPTIONS.is_initialized() {
        let initialized = buffer.read(buf::OPTIONS_INITIALIZED);
        let should_copy = copies_buffer_options(initialized, flags & ENTER != 0);
        if should_copy || flags & ALWAYS != 0 {
            let keep_help = (flags & NOHELP != 0 && buffer.read(buf::HELP)) || initialized;
            take_global_values(buffer, initialized, keep_help);
            took_keywords = !keep_help;
        }
        if should_copy {
            buffer.write(buf::OPTIONS_INITIALIZED, true);
        }
    }
    fill_buffer_texts(buffer);
    if took_keywords {
        crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab(buffer, false);
    }
}

fn take_global_values(buffer: &mut LiveBufferMut<'_>, initialized: bool, keep_help: bool) {
    use crate::option_callbacks::{self, CallbackUse};
    const NOWHERE: OptionContext = OptionContext {
        id: 0,
        sequence: 0,
        line: 0,
        channel: 0,
    };
    buffer.write(buf::SCRIPT_CONTEXTS, [NOWHERE; _]);
    let kept_keywords = if keep_help {
        buffer.replace_text(buf::ISKEYWORD, None)
    } else {
        None
    };
    crate::value::window::free_buf_options(buffer, !initialized);
    if !initialized {
        buffer.write(buf::READONLY, 0);
        buffer.set_text(buf::FILEENCODING, Some(global::FILEENCODING.copy_text()));
        let format = match global::FILEFORMATS.first_byte() {
            b'm' => OptionText::copy_of(b"mac"),
            b'd' => OptionText::copy_of(b"dos"),
            b'u' => OptionText::copy_of(b"unix"),
            _ => global::FILEFORMAT.copy_text(),
        };
        buffer.set_text(buf::FORMAT, Some(format));
        buffer.set_text(buf::HIDDEN, Some(OptionText::unset()));
        buffer.set_text(buf::TYPE, Some(OptionText::unset()));
    }

    for index in TAKEN {
        take_global(buffer, index);
    }
    if reovim_base::cmdmod::flags() & BUFFER_NO_SWAP != 0 {
        buffer.write(buf::SWAPFILE, 0);
    } else {
        take_global(buffer, ids::K_OPT_SWAPFILE);
    }
    for entry in BINARY_FIELDS.iter().chain(&PASTE_FIELDS) {
        copy_value(entry.saved_global, entry.saved.of(buffer.as_ref()));
    }
    buffer.set_text(
        buf::SOFT_TABSTOP_SAVED,
        VARSOFTTABSTOP_NOPASTE
            .is_initialized()
            .then(|| VARSOFTTABSTOP_NOPASTE.copy_text()),
    );
    read_tabstops(buffer, buf::SOFT_TABSTOP_TEXT, buf::SOFT_TABSTOPS);
    let number = reovim_base::buffer_store::BufferNumber::of(buffer.as_ref());
    option_callbacks::use_global_complete(number);
    option_callbacks::use_global(number, CallbackUse::Complete);
    option_callbacks::use_global(number, CallbackUse::Omni);
    option_callbacks::use_global(number, CallbackUse::Tag);
    crate::upcalls_l3::reovim_upcall_l3_spell_compile_cap(buffer.as_ref().sub_ref(buf::SYNBLOCK));
    {
        let mut syntax = buffer.sub_mut(buf::SYNBLOCK);
        syntax.set_text(synblock::ISKEYWORD, Some(OptionText::unset()));
        syntax.write(synblock::SPELL_OPTIONS, SPO_FLAGS.get());
    }
    buffer.write(buf::CHANNEL, 0);
    // 'filetype' must be detected and 'syntax' must be set.
    buffer.set_text(buf::FILETYPE, Some(OptionText::unset()));
    buffer.set_text(buf::SYNTAX_OPTION, Some(OptionText::unset()));
    // The state of the keymap is better taken over than reset, though it is not an option.
    let keymap = buffer.read(buf::KEYMAP_STATE);
    buffer.write(buf::KEYMAP_STATE, keymap | KEYMAP_INIT);

    // Of an option that is normally global the global value counts.
    for variable in &LOCAL_VARIABLES {
        if let LocalVariable::Buffer(field, unset) = variable {
            unset.give(field.of(buffer.as_ref()));
        }
    }
    buffer.write(buf::BACKUP_FLAGS, 0);
    buffer.write(buf::TAG_FLAGS, 0);
    buffer.write(buf::COMPLETE_FLAGS, 0);

    if keep_help {
        buffer.set_text(buf::ISKEYWORD, kept_keywords);
        copy_buffer_tabstops(buffer);
        return;
    }
    take_global(buffer, ids::K_OPT_ISKEYWORD);
    take_global(buffer, ids::K_OPT_TABSTOP);
    take_global(buffer, ids::K_OPT_VARTABSTOP);
    copy_buffer_tabstops(buffer);
    buffer.write(buf::HELP, false);
    if buffer.read_cstr_bytes(buf::TYPE).first() == Some(&b'h') {
        buffer.set_text(buf::TYPE, Some(OptionText::unset()));
    }
    take_global(buffer, ids::K_OPT_MODIFIABLE);
}

/// `set_options_bin()`: keeps the options that disturb a binary file and sets them to zero, or gives
/// them back, when 'binary' goes from `old` to `new`.
pub extern "C" fn reovim_set_options_bin(old: i32, new: i32, flags: i32) {
    let local = reovim_base::live_state::current_buffer().filter(|_| flags & 1 == 0);
    let global = flags & 2 == 0;
    if new != 0 {
        for entry in &BINARY_FIELDS {
            if let Some(buffer) = local {
                if old == 0 {
                    entry.save_local(buffer);
                }
                entry.clear_local(buffer);
            }
            if global {
                if old == 0 {
                    entry.save_global();
                }
                entry.clear_global();
            }
        }
        if global {
            // For the argument "-b".
            global::BINARY.set(true);
        }
    } else if old != 0 {
        for entry in &BINARY_FIELDS {
            if let Some(buffer) = local {
                entry.restore_local(buffer);
            }
            if global {
                entry.restore_global();
            }
        }
    }
    set_option_contexts(flags, &SET_WITH_BINARY);
}

/// The global options that 'paste' switches off, and what they were before.
static SWITCHED_OFF: [(&BoolOption, BoolOption); 4] = [
    (&global::SHOWMATCH, BoolOption::new()),
    (&global::SMARTTAB, BoolOption::new()),
    (&global::RULER, BoolOption::new()),
    (&global::REVINS, BoolOption::new()),
];
/// The value of 'paste' at the last call of [`reovim_did_set_paste`].
static WAS_PASTE: AtomicBool = AtomicBool::new(false);

pub fn reovim_did_set_paste(_args: &mut OptionSet<'_>) -> Option<OptionError> {
    let paste = global::PASTE.get();
    let was_paste = WAS_PASTE.load(Relaxed);
    let ruler = global::RULER.tri_state();
    if paste {
        if !was_paste {
            save_for_paste();
        }
        // Also when 'paste' is on already.
        for mut buffer in
            reovim_base::live_state::buffers().map(|buffer| buffer.raw().as_live_mut())
        {
            for entry in &PASTE_FIELDS {
                entry.clear_local(buffer.as_ref());
            }
            buffer.set_text(buf::SOFT_TABSTOP_TEXT, Some(OptionText::unset()));
            drop(buffer.replace(buf::SOFT_TABSTOPS, Columns::default()));
        }
        if ruler != 0 {
            crate::value::window::host::status_redraw_all();
        }
        for (option, _) in &SWITCHED_OFF {
            option.set(false);
        }
        for entry in &PASTE_FIELDS {
            entry.clear_global();
        }
        drop(global::VARSOFTTABSTOP.replace(OptionText::unset()));
    } else if was_paste {
        for mut buffer in
            reovim_base::live_state::buffers().map(|buffer| buffer.raw().as_live_mut())
        {
            for entry in &PASTE_FIELDS {
                entry.restore_local(buffer.as_ref());
            }
            let text = buffer.as_ref().cell(buf::SOFT_TABSTOP_SAVED).copy_text();
            buffer.set_text(buf::SOFT_TABSTOP_TEXT, Some(text));
            read_tabstops(&mut buffer, buf::SOFT_TABSTOP_TEXT, buf::SOFT_TABSTOPS);
        }
        for (option, saved) in &SWITCHED_OFF {
            option.set_tri_state(saved.tri_state());
        }
        if ruler != global::RULER.tri_state() {
            crate::value::window::host::status_redraw_all();
        }
        for entry in &PASTE_FIELDS {
            entry.restore_global();
        }
        drop(global::VARSOFTTABSTOP.replace(VARSOFTTABSTOP_NOPASTE.copy_text()));
    }
    WAS_PASTE.store(paste, Relaxed);
    set_option_contexts(3, &SET_WITH_PASTE);
    None
}

/// Keeps the values that 'paste' changes.
fn save_for_paste() {
    fn unless_empty(option: &StringOption) -> Option<OptionText> {
        (!option.is_empty()).then(|| option.copy_text())
    }
    for mut buffer in reovim_base::live_state::buffers().map(|buffer| buffer.raw().as_live_mut()) {
        for entry in &PASTE_FIELDS {
            entry.save_local(buffer.as_ref());
        }
        let text = unless_empty(buffer.as_ref().cell(buf::SOFT_TABSTOP_TEXT));
        buffer.set_text(buf::SOFT_TABSTOP_SAVED, text);
    }
    for (option, saved) in &SWITCHED_OFF {
        saved.set_tri_state(option.tri_state());
    }
    for entry in &PASTE_FIELDS {
        entry.save_global();
    }
    drop(VARSOFTTABSTOP_NOPASTE.exchange(unless_empty(&global::VARSOFTTABSTOP)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_taken_option_has_a_global_and_a_local_value_of_one_type() {
        let others = [
            ids::K_OPT_SWAPFILE,
            ids::K_OPT_ISKEYWORD,
            ids::K_OPT_TABSTOP,
            ids::K_OPT_VARTABSTOP,
            ids::K_OPT_MODIFIABLE,
        ];
        for index in TAKEN.into_iter().chain(others) {
            let option = lifecycle::reovim_get_option(index);
            let global = option.global_slot().map(OptionSlot::kind);
            assert!(global.is_some(), "{:?}", option.name);
            assert_eq!(
                global,
                LOCAL_VARIABLES[index as usize].kind(),
                "{:?}",
                option.name
            );
            assert!(option.scope_indices[2] >= 0, "{:?}", option.name);
        }
    }
}
