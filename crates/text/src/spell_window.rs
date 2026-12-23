//! Typed view of the spell state in a `synblock_T`: the block of a buffer, or the block a window
//! owns after `:ownsyntax`.
use crate::{regex_types::Prog, spell_dictionary::partition_midword_bytes, spell_models::Language};
use core::ffi::c_void;
use reovim_base::{
    allocation::{reovim_xmemdupz, xfree},
    garray::{self, GArray},
    typed_refs::{
        FieldOffset, LiveBuffer, LiveSynBlock, LiveWindow, SynBlockTag, buf, synblock, win,
    },
};

/// Spell state of one live syntax block.
pub struct SpellBlock<'a>(LiveSynBlock<'a>);

/// Copies `items` into memory that C code frees with `xfree`.
fn to_c_array<T: Copy>(items: &[T]) -> *mut T {
    // SAFETY: the source is a live slice.
    unsafe { reovim_xmemdupz(items.as_ptr().cast(), size_of_val(items)) }.cast()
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

    /// The block a C caller passes; `None` for null.
    ///
    /// # Safety
    /// `block` is null or a live `synblock_T`.
    pub unsafe fn from_raw(block: *mut c_void) -> Option<Self> {
        // SAFETY: the caller guarantees it.
        unsafe { LiveSynBlock::from_raw(block) }.map(Self)
    }

    fn write<T>(&mut self, field: FieldOffset<SynBlockTag, T>, value: T) {
        // SAFETY: the block is live, and all code that writes it runs on the main thread.
        unsafe { self.0.raw().write(field, value) }
    }

    /// `'spelllang'`.
    pub fn spelllang(&self) -> &[u8] {
        self.0.read_cstr_bytes(synblock::SPELL_LANGUAGE)
    }

    /// `'spellfile'`.
    pub fn spellfile(&self) -> &[u8] {
        self.0.read_cstr_bytes(synblock::SPELL_FILE)
    }

    /// `'spellfile'` for code that walks the C string.
    pub fn spellfile_ptr(&self) -> *mut u8 {
        self.0.read(synblock::SPELL_FILE)
    }

    /// The flags of `'spelloptions'`.
    pub fn options(&self) -> u32 {
        self.0.read(synblock::SPELL_OPTIONS)
    }

    /// `'spellcapcheck'`.
    pub fn cap_pattern(&self) -> &[u8] {
        self.0.read_cstr_bytes(synblock::CAP_PATTERN)
    }

    /// The compiled `'spellcapcheck'`; null when the option is empty.
    pub fn cap_program(&self) -> *mut Prog {
        self.0.read(synblock::CAP_PROGRAM).cast()
    }

    /// Stores `program` and returns the one it replaces, which the caller frees or keeps using.
    pub fn replace_cap_program(&mut self, program: *mut Prog) -> *mut Prog {
        let old = self.cap_program();
        self.write(synblock::CAP_PROGRAM, program.cast());
        old
    }

    /// Whether `'spelllang'` has "cjk".
    pub fn cjk(&self) -> bool {
        self.0.read(synblock::CJK) != 0
    }

    pub fn set_cjk(&mut self, on: bool) {
        self.write(synblock::CJK, i32::from(on));
    }

    /// Which characters below 256 join two parts of a word.
    pub fn midwords(&self) -> &[bool; 256] {
        // SAFETY: `b_spell_ismw` is an initialized array in the live block, and only `&mut self`
        // methods change it.
        unsafe { &*self.0.field_ptr(synblock::MIDWORDS) }
    }

    /// The other characters that join two parts of a word, as UTF-8.
    pub fn multibyte_midwords(&self) -> &[u8] {
        self.0.read_cstr_bytes(synblock::MIDWORDS_MULTIBYTE)
    }

    fn set_multibyte_midwords(&mut self, midwords: &[u8]) {
        let old = self.0.read(synblock::MIDWORDS_MULTIBYTE);
        let new = if midwords.is_empty() {
            core::ptr::null_mut()
        } else {
            to_c_array(midwords)
        };
        self.write(synblock::MIDWORDS_MULTIBYTE, new);
        // SAFETY: the block owned `old`, which is null or came from `xmalloc`.
        unsafe { xfree(old.cast()) }
    }

    pub fn clear_midwords(&mut self) {
        self.write(synblock::MIDWORDS, [false; 256]);
        self.set_multibyte_midwords(b"");
    }

    /// Adds the characters of a `MIDWORD` line.
    pub fn add_midwords(&mut self, midwords: &[u8]) {
        let mut ascii = *self.midwords();
        let mut multibyte = self.multibyte_midwords().to_vec();
        let before = multibyte.len();
        let arabic = crate::spell_characters::arabic_shaping();
        partition_midword_bytes(midwords, arabic, &mut ascii, &mut multibyte);
        self.write(synblock::MIDWORDS, ascii);
        if multibyte.len() != before {
            self.set_multibyte_midwords(&multibyte);
        }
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

    /// Replaces the loaded languages. Parsing again mostly gives the same ones: `spellbadword()` does
    /// it for each word when 'spell' is off.
    pub fn set_languages(&mut self, languages: &[Language]) {
        if self.languages() == languages {
            return;
        }
        self.clear_languages();
        if languages.is_empty() {
            return;
        }
        let len = i32::try_from(languages.len()).expect("'spelllang' has few parts");
        let array = GArray {
            len,
            maxlen: len,
            itemsize: size_of::<Language>() as i32,
            growsize: 2,
            data: to_c_array(languages).cast(),
        };
        self.write(synblock::LANGUAGES, array);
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
