//! Word/prefix/compound trees share one Rust lookup state and dictionary owner.
use crate::{
    regex_engine::Program,
    spell_characters::{self as characters},
    spell_dictionary::{self as dictionary},
    spell_files,
    spell_models::{Language, Slang, byte_at, child_at, index_at},
    spell_window::SpellBlock,
};
use reovim_base::upcalls::emsg_cstr;
use reovim_base::{mbyte::head_off, typed_refs::LiveWindow};
use std::rc::Rc;

const OPT_SPO_FLAG_CAMEL: u32 = 1;
const HLF_SPB: i32 = 37;
const HLF_SPC: i32 = 38;
const HLF_SPR: i32 = 39;
const HLF_SPL: i32 = 40;

/// What stands at the start of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checked {
    /// How many bytes it takes: a word, or one character that is not in a word.
    pub len: usize,
    /// The highlight group of the mistake; `None` when there is none.
    pub bad: Option<i32>,
}

impl Checked {
    fn good(len: usize) -> Self {
        Self { len, bad: None }
    }
}

/// One resolved language entry (`Language` metadata + reference-counted `Slang` dictionary).
struct ResolvedLanguage {
    lang: Language,
    slang: Rc<Slang>,
}

/// Resolved languages for one checked line, stored inline for up to 3 languages so redrawing
/// a spell-checked line does no heap allocation and no per-word `STORE` / `Rc` lookup.
enum ResolvedLanguages {
    Empty,
    One([ResolvedLanguage; 1]),
    Two([ResolvedLanguage; 2]),
    Three([ResolvedLanguage; 3]),
    Many(Vec<ResolvedLanguage>),
}

impl ResolvedLanguages {
    fn resolve(languages: &[Language]) -> Self {
        if languages.is_empty() {
            return Self::Empty;
        }
        spell_files::with_store(|store| {
            let mut iter = languages.iter().filter_map(|&lang| {
                store
                    .get_rc(lang.lp_slang)
                    .map(|slang| ResolvedLanguage { lang, slang })
            });
            let Some(first) = iter.next() else {
                return Self::Empty;
            };
            let Some(second) = iter.next() else {
                return Self::One([first]);
            };
            let Some(third) = iter.next() else {
                return Self::Two([first, second]);
            };
            let Some(fourth) = iter.next() else {
                return Self::Three([first, second, third]);
            };
            let mut vec = Vec::with_capacity(languages.len());
            vec.push(first);
            vec.push(second);
            vec.push(third);
            vec.push(fourth);
            vec.extend(iter);
            Self::Many(vec)
        })
    }

    #[inline]
    fn as_slice(&self) -> &[ResolvedLanguage] {
        match self {
            Self::Empty => &[],
            Self::One(a) => a,
            Self::Two(a) => a,
            Self::Three(a) => a,
            Self::Many(v) => v,
        }
    }
}

/// Per-line spell checker that resolves a window's spell block, languages, `'spelloptions'`,
/// and `'spellcapcheck'` program once per line instead of per word.
///
/// Holds no `RefCell` borrow of the spell file store; drop before invoking user scripts or
/// decoration providers.
pub struct LineChecker<'a> {
    window: LiveWindow<'a>,
    block_options: u32,
    cap_program: Option<Program>,
    languages: ResolvedLanguages,
}

impl<'a> LineChecker<'a> {
    /// Resolves the active languages and options of `window` once for checking words on a line.
    pub fn new(window: LiveWindow<'a>) -> Self {
        let block = SpellBlock::of_window(window);
        let langs = block.languages();
        let languages = ResolvedLanguages::resolve(&langs);
        let block_options = block.options();
        let cap_program = block.cap_program();
        Self {
            window,
            block_options,
            cap_program,
            languages,
        }
    }

    /// Checks the word that `text` starts with using the languages resolved for this line.
    pub fn check(&self, text: &[u8], mut cap: Option<&mut i32>, mut count: bool) -> Checked {
        let arabic = characters::arabic_shaping();
        let first = text.first().copied().unwrap_or(0);
        if first <= 32 {
            return Checked::good(1);
        }
        let languages = self.languages.as_slice();
        let Some(mut state) = MatchInfo::new(self.window, languages, text) else {
            return Checked::good(1);
        };
        let m = &mut state;
        let mut number = 0usize;
        let mut wrong_caps = 0usize;
        let mut is_camel = false;
        if first.is_ascii_digit() {
            let digits = |from: usize, is_digit: fn(&u8) -> bool| {
                from + text[from..]
                    .iter()
                    .take_while(|&byte| is_digit(byte))
                    .count()
            };
            number = match text {
                [b'0', b'b' | b'B', ..] => digits(2, |byte| matches!(byte, b'0' | b'1')),
                [b'0', b'x' | b'X', ..] => digits(2, u8::is_ascii_hexdigit),
                _ => digits(0, u8::is_ascii_digit),
            };
        }
        if characters::starts_word(self.window, text) {
            if self.block_options & OPT_SPO_FLAG_CAMEL != 0 {
                let block = SpellBlock::of_window(self.window);
                (m.mi_fend, is_camel) = characters::camel_split(text, &block);
            } else {
                loop {
                    m.mi_fend = advance(text, m.mi_fend, arabic);
                    if m.byte(m.mi_fend) == 0
                        || !characters::starts_word(self.window, &text[m.mi_fend..])
                    {
                        break;
                    }
                }
            }
            if cap.as_deref() == Some(&0)
                && self.cap_program.is_some()
                && !characters::upper(characters::decode_first_char(text).1)
            {
                wrong_caps = m.mi_fend;
            }
        }
        if let Some(cap) = cap.as_deref_mut() {
            *cap = -1;
        }
        m.mi_end = m.mi_fend;
        if m.byte(m.mi_fend) != 0 {
            m.mi_fend = advance(text, m.mi_fend, arabic);
        }
        characters::casefold_window(self.window, &text[..m.mi_fend], &mut m.mi_fword);
        m.mi_fwordlen = characters::cstr_slice(&m.mi_fword).len() as i32;
        if is_camel && m.mi_fwordlen > 0 {
            m.mi_fword[m.mi_fwordlen as usize - 1] = 32;
        }
        m.mi_result = BAD;
        m.mi_result2 = BAD;
        for entry in m.languages {
            m.mi_lp = &entry.lang;
            let p = entry.slang.as_ref();
            if p.sl_ftrie.is_empty() {
                continue;
            }
            find(m, p, FOLD);
            find(m, p, KEEP);
            prefix(m, p, FOLD);
            if p.sl_nobreak && m.mi_result == BAD && m.mi_result2 != BAD {
                m.mi_result = m.mi_result2;
                m.mi_end = m.mi_end2;
            }
            if count && m.mi_result == OK {
                if m.mi_end < 254 {
                    p.record_wordcount(&text[..m.mi_end], 1);
                }
                count = false;
            }
        }
        let mut bad = None;
        if m.mi_result != OK {
            if number > 0 {
                if m.mi_result == BAD || m.mi_result == BANNED {
                    return Checked::good(number);
                }
            } else if !characters::starts_plain_word(self.window, text) {
                if let Some(cap) = cap
                    && let Some(program) = self.cap_program.clone()
                {
                    let mut matched = crate::regex_types::Match::new(Some(program), false);
                    if matched.is_match_start(text)
                        && let Some((_, end)) = matched.range(0)
                    {
                        *cap = end as i32;
                    }
                }
                return Checked::good(advance(text, 0, arabic));
            } else if m.mi_end == 0 {
                m.mi_end = advance(text, 0, arabic);
            } else if m.mi_result == BAD {
                let first_lang = m.languages[0].slang.as_ref();
                if first_lang.sl_nobreak && !first_lang.sl_ftrie.is_empty() {
                    let saved = m.mi_result;
                    m.mi_lp = &m.languages[0].lang;
                    let mut at = 0;
                    let mut folded = 0;
                    loop {
                        at = advance(text, at, arabic);
                        folded = advance(&m.mi_fword, folded, arabic);
                        if at >= m.mi_end {
                            break;
                        }
                        m.mi_compoff = folded as i32;
                        find(m, first_lang, COMPOUND);
                        if m.mi_result != BAD {
                            m.mi_end = at;
                            break;
                        }
                    }
                    m.mi_result = saved;
                }
            }
            bad = Some(match m.mi_result {
                BAD | BANNED => HLF_SPB,
                RARE => HLF_SPR,
                _ => HLF_SPL,
            });
        }
        if wrong_caps > 0 && (m.mi_result == OK || m.mi_result == RARE) {
            return Checked {
                len: wrong_caps,
                bad: Some(HLF_SPC),
            };
        }
        Checked { len: m.mi_end, bad }
    }
}

/// The word that is looked for. Its places (`mi_end` and the like) are offsets in `text`.
struct MatchInfo<'a> {
    /// The languages of `mi_win`, and the one that is tried now.
    languages: &'a [ResolvedLanguage],
    mi_lp: &'a Language,
    /// The text from the word on, which ends at its first NUL or where the slice ends.
    text: &'a [u8],
    /// The part of `text` that the trees can match, without a NUL.
    word: &'a [u8],
    mi_end: usize,
    mi_fend: usize,
    mi_cend: Option<usize>,
    mi_fword: [u8; 255],
    mi_fwordlen: i32,
    mi_prefarridx: i32,
    mi_prefcnt: i32,
    mi_prefixlen: i32,
    mi_cprefixlen: i32,
    mi_compoff: i32,
    /// One flag for each part of a compound, with a NUL behind them.
    mi_compflags: [u8; 256],
    mi_complen: i32,
    mi_compextra: i32,
    mi_result: i32,
    mi_capflags: i32,
    mi_win: LiveWindow<'a>,
    mi_result2: i32,
    mi_end2: usize,
}

impl<'a> MatchInfo<'a> {
    /// `None` when `window` has no languages.
    fn new(
        window: LiveWindow<'a>,
        languages: &'a [ResolvedLanguage],
        text: &'a [u8],
    ) -> Option<Self> {
        Some(Self {
            languages,
            mi_lp: &languages.first()?.lang,
            text,
            word: characters::cstr_slice(&text[..text.len().min(WORD_TEXT_LEN)]),
            mi_end: 0,
            mi_fend: 0,
            mi_cend: None,
            mi_fword: [0u8; 255],
            mi_fwordlen: 0,
            mi_prefarridx: 0,
            mi_prefcnt: 0,
            mi_prefixlen: 0,
            mi_cprefixlen: 0,
            mi_compoff: 0,
            mi_compflags: [0u8; 256],
            mi_complen: 0,
            mi_compextra: 0,
            mi_result: 0,
            mi_capflags: 0,
            mi_win: window,
            mi_result2: 0,
            mi_end2: 0,
        })
    }

    /// The byte at `at` of the text, 0 where it ends.
    fn byte(&self, at: usize) -> u8 {
        self.text.get(at).copied().unwrap_or(0)
    }

    /// The text that the tree of a mode looks at: the text as it is, or the case-folded word.
    fn input(&self, kept: bool) -> &[u8] {
        if kept { self.text } else { &self.mi_fword }
    }

    /// [`Self::input`] without a NUL and what is behind it, as far as a word can reach.
    fn input_text(&self, kept: bool) -> &[u8] {
        if kept {
            self.word
        } else {
            characters::cstr_slice(&self.mi_fword)
        }
    }

    fn input_byte(&self, kept: bool, at: i32) -> u8 {
        self.input(kept).get(at as usize).copied().unwrap_or(0)
    }
}
const FOLD: i32 = 0;
const KEEP: i32 = 1;
const PREFIX: i32 = 2;
const COMPOUND: i32 = 3;
const KEEP_COMPOUND: i32 = 4;
const BANNED: i32 = -1;
const RARE: i32 = 0;
const OK: i32 = 1;
const LOCAL: i32 = 2;
const BAD: i32 = 3;
/// Pure Safe Rust C `strncmp(a, b, n) == 0` on NUL-trimmed byte slices.
pub fn cstr_prefix_eq(a: &[u8], b: &[u8], n: usize) -> bool {
    let a_prefix = &a[..a.len().min(n)];
    let b_prefix = &b[..b.len().min(n)];
    a_prefix == b_prefix
}
fn cluster_len(bytes: &[u8], arabic: bool) -> usize {
    reovim_base::grapheme::cluster_len_slice::<false>(bytes, arabic, |a, b, state| {
        reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state))
    })
}

fn corresponding_offset(folded: &[u8], original: &[u8], len: usize, arabic: bool) -> usize {
    if cstr_prefix_eq(folded, original, len) {
        return len;
    }
    let mut s_off = 0usize;
    let mut p_off = 0usize;
    while s_off < len {
        let sl = cluster_len(&folded[s_off..], arabic);
        let pl = cluster_len(&original[p_off..], arabic);
        if sl == 0 {
            break;
        }
        s_off += sl;
        p_off += pl;
    }
    p_off
}

/// The text of a word is compared for at most `MAXWLEN` (254) characters of at most six bytes; a
/// little more shows where the last character ends.
const WORD_TEXT_LEN: usize = 254 * 6 + 64;

/// Where the character at `at` of `text` ends; `at` itself at the end of the text.
fn advance(text: &[u8], at: usize, arabic: bool) -> usize {
    at + text
        .get(at..)
        .map_or(0, |rest| characters::cluster_len_spell(rest, arabic))
}

/// Folds the next part of the text behind the folded word. Gives how many bytes were added.
fn more(m: &mut MatchInfo<'_>) -> i32 {
    let arabic = characters::arabic_shaping();
    let start = m.mi_fend;
    loop {
        m.mi_fend = advance(m.text, m.mi_fend, arabic);
        if m.byte(m.mi_fend) == 0 || !characters::starts_word(m.mi_win, &m.text[m.mi_fend..]) {
            break;
        }
    }
    if m.byte(m.mi_fend) != 0 {
        m.mi_fend = advance(m.text, m.mi_fend, arabic);
    }
    let fword_off = m.mi_fwordlen.max(0) as usize;
    if let Some(dst) = m.mi_fword.get_mut(fword_off..254) {
        characters::casefold_window(m.mi_win, &m.text[start..m.mi_fend], dst);
    }
    let added = m.mi_fword.get(fword_off..).unwrap_or_default();
    let len = characters::cstr_slice(added).len() as i32;
    m.mi_fwordlen += len;
    len
}
fn prefix(m: &mut MatchInfo<'_>, p: &Slang, mode: i32) {
    let bytes = p.sl_ptrie.byts.as_slice();
    if bytes.is_empty() {
        return;
    }
    let mut remaining = m.mi_fwordlen;
    let mut start = 0;
    if mode == COMPOUND {
        start = m.mi_compoff;
        remaining -= m.mi_compoff;
    }
    let indices = p.sl_ptrie.idxs.as_slice();
    let mut index = 0i32;
    let mut length = 0i32;
    loop {
        if remaining == 0 && m.byte(m.mi_fend) != 0 {
            remaining = more(m);
        }
        let mut count = i32::from(byte_at(bytes, index as usize));
        index += 1;
        if byte_at(bytes, index as usize) == 0 {
            m.mi_prefarridx = index;
            m.mi_prefcnt = count;
            while count > 0 && byte_at(bytes, index as usize) == 0 {
                index += 1;
                count -= 1;
            }
            m.mi_prefcnt -= count;
            m.mi_prefixlen = length;
            if mode == COMPOUND {
                m.mi_prefixlen += m.mi_compoff;
            }
            m.mi_cprefixlen = characters::nofold_length_bytes(
                &m.mi_fword[..m.mi_prefixlen.max(0) as usize],
                m.word,
                characters::arabic_shaping(),
            ) as i32;
            find(m, p, PREFIX);
            if count == 0 {
                break;
            }
        }
        let code = m.input_byte(false, start + length);
        if code == 0 {
            break;
        }
        let Some(found) = child_at(bytes, index, count, code) else {
            break;
        };
        index = index_at(indices, found as usize);
        length += 1;
        remaining -= 1;
    }
}
/// How many characters of `text` start in `from..to`. `text` ends where it ends or at a NUL.
fn clusters_between(text: &[u8], from: i32, to: i32, arabic: bool) -> i32 {
    let (mut at, to) = (from.max(0) as usize, to.max(0) as usize);
    let mut count = 0;
    while at < to {
        let next = advance(text, at, arabic);
        if next == at {
            break;
        }
        at = next;
        count += 1;
    }
    count
}

/// The places in a tree where a word can end: the length of the word and the index behind its end.
/// Few words have more than a handful, so there is room for these without memory to clear or to get.
#[derive(Default)]
struct WordEnds {
    first: [(i32, i32); 8],
    more: Vec<(i32, i32)>,
    count: usize,
}

impl WordEnds {
    /// No word is longer.
    const MAX: usize = 254;

    fn push(&mut self, end: (i32, i32)) {
        match self.first.get_mut(self.count) {
            Some(slot) => *slot = end,
            None => self.more.push(end),
        }
        self.count += 1;
    }

    /// Takes the longest word.
    fn pop(&mut self) -> Option<(i32, i32)> {
        self.count = self.count.checked_sub(1)?;
        self.more
            .pop()
            .or_else(|| self.first.get(self.count).copied())
    }
}

fn find(m: &mut MatchInfo<'_>, p: &Slang, mode: i32) {
    let arabic = characters::arabic_shaping();
    // The trees of words that keep their case see the text itself, the others the folded word.
    let kept = mode == KEEP || mode == KEEP_COMPOUND;
    let tree = if kept { &p.sl_ktrie } else { &p.sl_ftrie };
    let mut length = match mode {
        PREFIX => m.mi_prefixlen,
        COMPOUND | KEEP_COMPOUND => m.mi_compoff,
        _ => 0,
    };
    let mut remaining = if kept { 9999 } else { m.mi_fwordlen - length };
    let (bytes, indices) = (tree.byts.as_slice(), tree.idxs.as_slice());
    if bytes.is_empty() {
        return;
    }
    let mut index = 0i32;
    let mut ends = WordEnds::default();
    loop {
        if remaining <= 0 && m.byte(m.mi_fend) != 0 {
            remaining = more(m);
        }
        let mut count = i32::from(byte_at(bytes, index as usize));
        index += 1;
        if byte_at(bytes, index as usize) == 0 {
            if ends.count == WordEnds::MAX {
                emsg_cstr(c"E759: Format error in spell file");
                return;
            }
            ends.push((length, index));
            index += 1;
            count -= 1;
            while count > 0 && byte_at(bytes, index as usize) == 0 {
                index += 1;
                count -= 1;
            }
            if count == 0 {
                break;
            }
        }
        let mut code = m.input_byte(kept, length);
        if code == 0 {
            break;
        }
        if code == 9 {
            code = 32;
        }
        let Some(found) = child_at(bytes, index, count, code) else {
            break;
        };
        index = index_at(indices, found as usize);
        length += 1;
        remaining -= 1;
        if code == 32 {
            loop {
                if remaining <= 0 && m.byte(m.mi_fend) != 0 {
                    remaining = more(m);
                }
                if !matches!(m.input_byte(kept, length), 9 | 32) {
                    break;
                }
                length += 1;
                remaining -= 1;
            }
        }
    }
    while let Some(end) = ends.pop() {
        (length, index) = end;
        let found_len = length;
        if head_off(m.input(kept), length as usize) > 0 {
            continue;
        }
        let rest = m.input(kept).get(length as usize..).unwrap_or_default();
        let ends_word = if characters::starts_word(m.mi_win, rest) {
            if p.sl_compprog.is_none() && !p.sl_nobreak {
                continue;
            }
            false
        } else {
            true
        };
        let mut prefix_found = false;
        if mode != KEEP {
            let input = m.input_text(kept);
            length = corresponding_offset(input, m.word, length.max(0) as usize, arabic) as i32;
        }
        let mut alternatives = i32::from(byte_at(bytes, (index - 1) as usize));
        while alternatives > 0 && byte_at(bytes, index as usize) == 0 {
            let current = index;
            index += 1;
            alternatives -= 1;
            let mut flags = index_at(indices, current as usize) as u32;
            if mode == FOLD {
                if m.mi_cend != Some(length as usize) {
                    m.mi_cend = Some(length as usize);
                    m.mi_capflags = characters::caps_until(m.word, length.max(0) as usize);
                }
                if m.mi_capflags == 0x80
                    || !characters::reovim_spell_valid_case(m.mi_capflags, flags as i32)
                {
                    continue;
                }
            } else if mode == PREFIX && !prefix_found {
                let result = dictionary::prefix(
                    m.mi_prefcnt,
                    m.mi_prefarridx,
                    flags as i32,
                    m.text.get(m.mi_cprefixlen as usize..).unwrap_or_default(),
                    p,
                    false,
                );
                if result == 0 {
                    continue;
                }
                if result & 0x0100_0000 != 0 {
                    flags |= 8;
                }
                prefix_found = true;
            }
            if p.sl_nobreak {
                if (mode == COMPOUND || mode == KEEP_COMPOUND) && flags & 0x10 == 0 {
                    m.mi_result = OK;
                    break;
                }
            } else if mode == COMPOUND || mode == KEEP_COMPOUND || !ends_word {
                if flags >> 24 == 0 || length - m.mi_compoff < p.sl_compminlen {
                    continue;
                }
                if p.sl_compminlen > 0 {
                    let count = clusters_between(m.word, m.mi_compoff, length, arabic);
                    if count < p.sl_compminlen {
                        continue;
                    }
                }
                if !ends_word
                    && m.mi_complen + m.mi_compextra + 2 > p.sl_compmax
                    && p.sl_compsylmax == 254
                {
                    continue;
                }
                if m.mi_complen > 0 && flags & 0x1000 != 0 {
                    continue;
                }
                if !ends_word && flags & 0x2000 != 0 {
                    continue;
                }
                let comp_flags = if m.mi_complen == 0 {
                    &p.sl_compstartflags
                } else {
                    &p.sl_compallflags
                };
                if !characters::byte_in_cstr_bytes(comp_flags, (flags >> 24) as i32) {
                    continue;
                }
                if dictionary::matches_compound_pattern(
                    m.input_text(kept),
                    length.max(0) as usize,
                    &p.sl_comppat,
                ) {
                    continue;
                }
                if mode == COMPOUND {
                    let off = corresponding_offset(
                        m.input_text(kept),
                        m.word,
                        m.mi_compoff.max(0) as usize,
                        arabic,
                    );
                    let caps = characters::caps_until(
                        m.word.get(off..).unwrap_or_default(),
                        (length.max(0) as usize).saturating_sub(off),
                    );
                    if caps == 0x80 || (caps == 4 && flags & 0x40 != 0) {
                        continue;
                    }
                    if caps != 4 {
                        let prev = characters::char_before(m.word, off.min(m.word.len()));
                        if if characters::starts_plain_word(m.mi_win, &m.word[prev..]) {
                            caps == 2
                        } else {
                            flags & 2 != 0 && caps != 2
                        } {
                            continue;
                        }
                    }
                }
                let part = m.mi_complen as usize;
                m.mi_compflags[part] = (flags >> 24) as u8;
                m.mi_compflags[part + 1] = 0;
                let compflags = characters::cstr_slice(&m.mi_compflags);
                if ends_word {
                    let mut folded = [0u8; 254];
                    if p.sl_compsylmax < 254 {
                        if kept {
                            let text = m.text.get(..length as usize).unwrap_or(m.text);
                            characters::casefold_window(m.mi_win, text, &mut folded);
                        } else {
                            let len = (found_len as usize).min(253);
                            folded[..len].copy_from_slice(&m.mi_fword[..len]);
                        }
                    }
                    if !dictionary::can_compound(p, characters::cstr_slice(&folded), compflags) {
                        continue;
                    }
                } else if p.sl_comprules.is_some() && !dictionary::compound_rule(p, compflags) {
                    continue;
                }
            } else if flags & 0x200 != 0 {
                continue;
            }
            let mut following = OK;
            if !ends_word {
                let saved_result = m.mi_result;
                let saved_end = m.mi_end;
                let saved_language = m.mi_lp;
                if p.sl_nobreak {
                    m.mi_result = BAD;
                }
                m.mi_compoff = found_len;
                if mode == KEEP {
                    m.mi_compoff = corresponding_offset(
                        m.word,
                        characters::cstr_slice(&m.mi_fword),
                        length.max(0) as usize,
                        arabic,
                    ) as i32;
                }
                m.mi_complen += 1;
                if flags & 0x800 != 0 {
                    m.mi_compextra += 1;
                }
                let languages = m.languages;
                let mut language_index = 0;
                while let Some(entry) = languages.get(language_index) {
                    let next_p = if p.sl_nobreak {
                        m.mi_lp = &entry.lang;
                        let lang = entry.slang.as_ref();
                        if lang.sl_ftrie.is_empty() || !lang.sl_nobreak {
                            language_index += 1;
                            continue;
                        }
                        lang
                    } else {
                        p
                    };
                    find(m, next_p, COMPOUND);
                    if !p.sl_nobreak || m.mi_result == BAD {
                        m.mi_compoff = length;
                        find(m, next_p, KEEP_COMPOUND);
                    }
                    if !p.sl_nobreak {
                        break;
                    }
                    language_index += 1;
                }
                m.mi_complen -= 1;
                if flags & 0x800 != 0 {
                    m.mi_compextra -= 1;
                }
                m.mi_lp = saved_language;
                if p.sl_nobreak {
                    following = m.mi_result;
                    m.mi_result = saved_result;
                    m.mi_end = saved_end;
                } else {
                    if m.mi_result == OK {
                        break;
                    }
                    continue;
                }
            }
            let result = if flags & 0x10 != 0 {
                BANNED
            } else if flags & 1 != 0 {
                if m.mi_lp.lp_region as u32 & (flags >> 16) != 0 {
                    OK
                } else {
                    LOCAL
                }
            } else if flags & 8 != 0 {
                RARE
            } else {
                OK
            };
            let end = length as usize;
            if following == BAD {
                if m.mi_result2 > result {
                    m.mi_result2 = result;
                    m.mi_end2 = end;
                } else if m.mi_result2 == result && m.mi_end2 < end {
                    m.mi_end2 = end;
                }
            } else if m.mi_result > result {
                m.mi_result = result;
                m.mi_end = end;
            } else if m.mi_result == result && m.mi_end < end {
                m.mi_end = end;
            }
            if m.mi_result == OK {
                break;
            }
        }
        if m.mi_result == OK {
            break;
        }
    }
}
/// `spell_check()`: looks at the word that `text` starts with, by the languages of `window`. `text`
/// ends at its first NUL or where the slice ends; the caller passes what follows the word too, which
/// can belong to it. `cap` is the column of a word that needs a capital: 0 when it is this one. It is
/// -1 afterwards, or where 'spellcapcheck' matches behind the end of a sentence. The word is counted
/// for `count`.
pub fn check(window: LiveWindow<'_>, text: &[u8], cap: Option<&mut i32>, count: bool) -> Checked {
    LineChecker::new(window).check(text, cap, count)
}

#[cfg(test)]
mod spell_lookup_safe_tests {
    use super::corresponding_offset;

    #[test]
    fn corresponding_offset_maps_casefolded_and_multibyte_prefixes() {
        assert_eq!(corresponding_offset(b"hello", b"hello", 3, false), 3);
        assert_eq!(
            corresponding_offset(b"cafe", "café".as_bytes(), 3, false),
            3
        );
        assert_eq!(
            corresponding_offset(b"cafe", "café".as_bytes(), 4, false),
            5
        );
    }
}
