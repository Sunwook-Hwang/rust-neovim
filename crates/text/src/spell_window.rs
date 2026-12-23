//! Typed view of the spell state in a `synblock_T`: the block of a buffer, or the block a window
//! owns after `:ownsyntax`.
use crate::spell_models::Language;
use reovim_base::{
    garray,
    typed_refs::{LiveBuffer, LiveSynBlock, LiveWindow, buf, synblock, win},
};

/// Spell state of one live syntax block.
pub struct SpellBlock<'a>(LiveSynBlock<'a>);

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

    /// `'spelllang'`.
    pub fn spelllang(&self) -> &[u8] {
        self.0.read_cstr_bytes(synblock::SPELL_LANGUAGE)
    }

    /// The loaded languages of `'spelllang'` (`b_langp`).
    pub fn languages(&self) -> &[Language] {
        let array = self.0.field_ptr(synblock::LANGUAGES);
        // SAFETY: `b_langp` of a live block is empty or holds `len` initialized `Language` entries,
        // and only `&mut self` methods change it.
        unsafe {
            match usize::try_from((*array).len) {
                Ok(len) if len > 0 => core::slice::from_raw_parts((*array).data.cast(), len),
                _ => &[],
            }
        }
    }

    /// Forgets the loaded languages, before the spell files they point at are freed.
    pub fn clear_languages(&mut self) {
        // SAFETY: `b_langp` of a live block is a `GArray` that owns its entries.
        unsafe { garray::reovim_ga_clear(self.0.field_ptr(synblock::LANGUAGES)) }
    }
}

/// Whether `'spell'` is on in `window` and `'spelllang'` names a language.
pub fn checks_spelling(window: LiveWindow<'_>) -> bool {
    window.read(win::SPELL) != 0 && !SpellBlock::of_window(window).spelllang().is_empty()
}

/// Whether `window` has a block of its own instead of the one of its buffer.
pub fn owns_block(window: LiveWindow<'_>) -> bool {
    window.buffer().is_none_or(|buffer| {
        window.read(win::SYNTAX) != buffer.sub_ref::<(), _>(buf::SYNBLOCK).as_ptr()
    })
}
