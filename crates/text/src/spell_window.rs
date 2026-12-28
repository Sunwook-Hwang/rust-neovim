//! Typed view of the spell state in a `synblock_T`: the block of a buffer, or the block a window
//! owns after `:ownsyntax`.
use crate::{
    regex_engine::Program, spell_dictionary::partition_midword_bytes, spell_models::Language,
};
use core::{
    any::Any,
    ops::Deref,
    sync::atomic::{AtomicBool, Ordering},
};
use reovim_base::option_text::{OptionBytes, OptionText};
use reovim_base::typed_refs::{
    FieldOffset, Link, LiveBuffer, LiveSynBlock, LiveWindow, SynBlockTag, buf, synblock, win,
};
use std::rc::Rc;

/// Spell state of one live syntax block.
pub struct SpellBlock<'a>(LiveSynBlock<'a>);

impl<'a> From<LiveSynBlock<'a>> for SpellBlock<'a> {
    fn from(block: LiveSynBlock<'a>) -> Self {
        Self(block)
    }
}

/// Snapshot of the loaded languages of a syntax block; remains valid even if the block changes.
pub struct Languages(Option<Rc<Box<dyn Any>>>);

impl Deref for Languages {
    type Target = [Language];

    #[inline]
    fn deref(&self) -> &[Language] {
        self.0
            .as_ref()
            .and_then(|held| held.downcast_ref::<Box<[Language]>>())
            .map_or(&[], Box::as_ref)
    }
}

impl<'a> SpellBlock<'a> {
    /// The block `window` checks its words with.
    pub fn of_window(window: LiveWindow<'a>) -> Self {
        Self(
            window
                .read_linked(win::SYNTAX)
                .expect("w_s of a live window is set"),
        )
    }

    /// The block of the current window.
    pub fn current() -> Self {
        Self::of_window(reovim_base::live_state::current_window().expect("curwin is set"))
    }

    /// The block `buffer` shares with all its windows that did not run `:ownsyntax`.
    pub fn of_buffer(buffer: LiveBuffer<'a>) -> Self {
        Self(buffer.sub_ref(buf::SYNBLOCK))
    }

    fn write<T>(&mut self, field: FieldOffset<SynBlockTag, T>, value: T) {
        self.0.raw().as_live_mut().write(field, value);
    }

    fn replace<T>(&mut self, field: FieldOffset<SynBlockTag, T>, value: T) -> T {
        self.0.raw().as_live_mut().replace(field, value)
    }

    /// `'spelllang'`.
    pub fn spelllang(&self) -> OptionBytes {
        self.0.read_cstr_bytes(synblock::SPELL_LANGUAGE)
    }

    /// `'spellfile'`.
    pub fn spellfile(&self) -> OptionBytes {
        self.0.read_cstr_bytes(synblock::SPELL_FILE)
    }

    /// The flags of `'spelloptions'`.
    pub fn options(&self) -> u32 {
        self.0.read(synblock::SPELL_OPTIONS)
    }

    /// `'spellcapcheck'`.
    pub fn cap_pattern(&self) -> OptionBytes {
        self.0.read_cstr_bytes(synblock::CAP_PATTERN)
    }

    /// The compiled `'spellcapcheck'`.
    pub fn cap_program(&self) -> Option<Program> {
        self.0.held(synblock::CAP_PROGRAM)?.downcast_ref().cloned()
    }

    pub fn set_cap_program(&mut self, program: Option<Program>) {
        let program = program.map(|program| Rc::new(Box::new(program) as Box<dyn Any>));
        drop(self.replace(synblock::CAP_PROGRAM, program));
    }

    /// Whether `'spelllang'` has "cjk".
    pub fn cjk(&self) -> bool {
        self.0.read(synblock::CJK) != 0
    }

    pub fn set_cjk(&mut self, on: bool) {
        self.write(synblock::CJK, i32::from(on));
    }

    /// Which characters below 256 join two parts of a word.
    pub fn midwords(&self) -> &'a [AtomicBool; 256] {
        self.0.cell(synblock::MIDWORDS)
    }

    /// The other characters that join two parts of a word, as UTF-8.
    pub fn multibyte_midwords(&self) -> OptionBytes {
        self.0.read_cstr_bytes(synblock::MIDWORDS_MULTIBYTE)
    }

    fn set_multibyte_midwords(&mut self, midwords: &[u8]) {
        let new = (!midwords.is_empty()).then(|| OptionText::copy_of(midwords));
        drop(self.0.cell(synblock::MIDWORDS_MULTIBYTE).exchange(new));
    }

    pub fn clear_midwords(&mut self) {
        for flag in self.midwords() {
            flag.store(false, Ordering::Relaxed);
        }
        self.set_multibyte_midwords(b"");
    }

    /// Adds the characters of a `MIDWORD` line.
    pub fn add_midwords(&mut self, midwords: &[u8]) {
        let current = self.midwords();
        let mut ascii = core::array::from_fn(|i| current[i].load(Ordering::Relaxed));
        let mut multibyte = self.multibyte_midwords().to_vec();
        let before = multibyte.len();
        let arabic = crate::spell_characters::arabic_shaping();
        partition_midword_bytes(midwords, arabic, &mut ascii, &mut multibyte);
        for (slot, value) in current.iter().zip(ascii) {
            slot.store(value, Ordering::Relaxed);
        }
        if multibyte.len() != before {
            self.set_multibyte_midwords(&multibyte);
        }
    }

    /// The loaded languages of `'spelllang'` (`b_langp`).
    pub fn languages(&self) -> Languages {
        Languages(self.0.held(synblock::LANGUAGES))
    }

    /// Forgets the loaded languages, before the spell files they point at are freed.
    pub fn clear_languages(&mut self) {
        drop(self.replace(synblock::LANGUAGES, None));
    }

    /// Replaces the loaded languages. Parsing again mostly gives the same ones: `spellbadword()` does
    /// it for each word when 'spell' is off.
    pub fn set_languages(&mut self, languages: &[Language]) {
        if &*self.languages() == languages {
            return;
        }
        let held = (!languages.is_empty()).then(|| {
            let boxed: Box<[Language]> = languages.to_vec().into_boxed_slice();
            Rc::new(Box::new(boxed) as Box<dyn Any>)
        });
        drop(self.replace(synblock::LANGUAGES, held));
    }
}

/// Whether `'spell'` is on in `window` and `'spelllang'` names a language.
pub fn checks_spelling(window: LiveWindow<'_>) -> bool {
    window.read(win::SPELL) != 0 && !SpellBlock::of_window(window).spelllang().is_empty()
}

/// Whether `window` has a block of its own instead of the one of its buffer.
pub fn owns_block(window: LiveWindow<'_>) -> bool {
    window
        .buffer()
        .is_none_or(|buffer| window.read(win::SYNTAX) != Link::from(buffer.sub_ref(buf::SYNBLOCK)))
}
