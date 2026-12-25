//! Language loading/options preserve SpellFileMissing and live buffer/window boundaries.
#[cfg(not(unix))]
use crate::upcalls::reovim_upcall_l3_same_file_nonunix as same_file_nonunix;
use crate::{
    spell_affix::{FormatArg, smsg_fmt},
    spell_characters::{self as characters, is_valid_language},
    spell_dictionary as dictionary,
    spell_files::{self, SpellFile},
    spell_models::Slang,
    spell_output::case_equal,
    spell_window::SpellBlock,
    upcalls::{
        reovim_upcall_ev_ac_apply_autocmds as apply_autocmds,
        reovim_upcall_l3_expand_env as expand_env,
        reovim_upcall_l3_regex_free_program as regex_free_program,
        reovim_upcall_l3_vim_regcomp as vim_regcomp,
        reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd,
        reovim_upcall_l4e_do_in_runtimepath as do_in_runtimepath,
        reovim_upcall_l6s_redraw_later as redraw_later,
    },
};
use core::{
    ffi::{CStr, c_void},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};
use reovim_base::{
    editor_globals, live_state,
    option_values::FILEIGNORECASE,
    paths::{HOST_PATH_FLAGS, tail_bytes},
    text,
    typed_refs::{LiveBuffer, LiveWindow, buf, win},
};

const UPD_NOT_VALID: i32 = 40;
/// Accept the words of all regions; also what `match_region_code` returns for an unknown region.
const REGION_ALL: i32 = 255;
const EVENT_SPELLFILEMISSING: i32 = 106;
const RE_MAGIC: i32 = 1;

/// `parse` is running.
static PARSING: AtomicBool = AtomicBool::new(false);

/// Equivalent to `path_full_compare(a, b, false, true) == kEqualFiles`.
pub fn same_file(a: Option<&CStr>, b: Option<&CStr>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    let mut expanded = [0u8; 4096];
    // SAFETY: `a` is NUL-terminated and `expanded` has 4096 writable bytes.
    unsafe {
        expand_env(a.as_ptr().cast(), expanded.as_mut_ptr(), 4096);
    }
    #[cfg(unix)]
    {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::MetadataExt;
        let expanded_bytes = CStr::from_bytes_until_nul(&expanded)
            .map(CStr::to_bytes)
            .unwrap_or(&expanded);
        let pa = OsStr::from_bytes(expanded_bytes);
        let pb = OsStr::from_bytes(b.to_bytes());
        match (std::fs::metadata(pa), std::fs::metadata(pb)) {
            (Ok(ma), Ok(mb)) => ma.dev() == mb.dev() && ma.ino() == mb.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        // SAFETY: `expanded` is NUL-terminated by `expand_env` and `b` is a valid `CStr`.
        unsafe { same_file_nonunix(expanded.as_ptr(), b.as_ptr().cast()) }
    }
}
/// `slang` was read from `path`.
pub(crate) fn is_from(slang: &Slang, path: &CStr) -> bool {
    same_file(Some(path), slang.fname_cstr())
}
// snprintf's fixed literal/%s output, preserving raw bytes and capacity-1 truncation.
pub fn join(out: &mut [u8], parts: &[&[u8]]) {
    if out.is_empty() {
        return;
    }
    let limit = out.len() - 1;
    let mut used = 0;
    for p in parts {
        let n = p.len().min(limit - used);
        out[used..used + n].copy_from_slice(&p[..n]);
        used += n;
    }
    out[used] = 0;
}
/// The language that `load` looks for in `'runtimepath'`.
struct LoadState<'a> {
    name: &'a CStr,
    loaded: bool,
    /// nvim forgets the name when a file does not load, and gives the next files an empty name.
    failed: bool,
    nobreak: bool,
}

impl LoadState<'_> {
    /// False for an empty item of `'spelllang'`: nvim looks for one file only and asks nothing.
    fn has_name(&self) -> bool {
        !self.failed && !self.name.is_empty()
    }

    fn load_file(&mut self, path: &CStr) -> bool {
        let name = if self.failed { c"" } else { self.name };
        let Some(file) = SpellFile::load(path, name, false) else {
            self.failed = true;
            return false;
        };
        let nobreak = self.nobreak;
        let has_nobreak = file.change(|slang| {
            if nobreak && slang.sl_add {
                slang.sl_nobreak = true;
            }
            slang.sl_nobreak
        });
        self.nobreak |= has_nobreak.unwrap_or(false);
        self.loaded = true;
        true
    }

    /// Loads the first file in `'runtimepath'` that matches `pattern`, or `all` of them.
    fn find(&mut self, pattern: &CStr, all: bool) -> bool {
        let cookie = ptr::from_mut(self).cast();
        // SAFETY: `load_found_files` gets `cookie` back during this call only.
        unsafe {
            do_in_runtimepath(
                pattern.as_ptr().cast(),
                i32::from(all),
                load_found_files,
                cookie,
            ) != 0
        }
    }
}

unsafe extern "C" fn load_found_files(
    count: i32,
    paths: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) -> bool {
    let Ok(count @ 1..) = usize::try_from(count) else {
        return false;
    };
    // SAFETY: `do_in_runtimepath` passes `count` paths and the `LoadState` of `LoadState::find`.
    let (paths, state) = unsafe {
        (
            core::slice::from_raw_parts(paths, count),
            &mut *cookie.cast::<LoadState<'_>>(),
        )
    };
    for path in paths {
        // SAFETY: each path is a NUL-terminated string.
        let path = unsafe { CStr::from_ptr(path.cast()) };
        if state.load_file(path) && !all {
            break;
        }
    }
    true
}

/// Runs the SpellFileMissing autocommands for `name`; false when there are none.
fn ask_for_spell_file(name: &CStr) -> bool {
    let Some(buffer) = live_state::current_buffer() else {
        return false;
    };
    let name = name.as_ptr().cast_mut().cast();
    // SAFETY: `name` and the name of the live current buffer are NUL-terminated.
    unsafe {
        apply_autocmds(
            EVENT_SPELLFILEMISSING,
            name,
            buffer.read(buf::FNAME),
            false,
            buffer.as_ptr(),
        )
    }
}

/// Keeps autocommands from deleting the current buffer.
fn lock_current_buffer(change: i32) {
    if let Some(mut buffer) = live_state::current_buffer_mut() {
        buffer.write(buf::LOCKED, buffer.read(buf::LOCKED) + change);
    }
}

fn pattern(buffer: &[u8]) -> &CStr {
    CStr::from_bytes_until_nul(buffer).unwrap_or_default()
}

/// Loads the spell files of language `name`. `asked`: an earlier call for the same part of
/// `'spelllang'` already ran the SpellFileMissing autocommands and gave the warning.
fn load(name: &CStr, asked: bool) {
    let mut state = LoadState {
        name,
        loaded: false,
        failed: false,
        nobreak: false,
    };
    let lang = name.to_bytes();
    // nvim's buffer: 80 bytes for the name, 5 more for "add." in front of the "spl".
    let mut file = [0u8; 85];
    let mut find = |state: &mut LoadState<'_>| {
        join(
            &mut file[..80],
            &[
                b"spell/",
                lang,
                b".",
                &characters::encoding_bytes(),
                b".spl",
            ],
        );
        if state.find(pattern(&file), false) {
            return true;
        }
        if !state.has_name() {
            return false;
        }
        join(&mut file[..80], &[b"spell/", lang, b".ascii.spl"]);
        state.find(pattern(&file), false)
    };
    lock_current_buffer(1);
    let mut found = find(&mut state);
    if !found && !asked && state.has_name() && ask_for_spell_file(name) {
        found = find(&mut state);
    }
    if found && state.loaded {
        let end = pattern(&file).count_bytes();
        file[end - 3..end + 5].copy_from_slice(b"add.spl\0");
        state.find(pattern(&file), true);
    } else if !found && !asked {
        report_missing(lang);
    }
    lock_current_buffer(-1);
}

fn report_missing(lang: &[u8]) {
    if editor_globals::starting() != 0 {
        // Asking to download the file has to wait until the user can answer.
        let mut command = [0u8; 512];
        join(
            &mut command,
            &[
                b"autocmd VimEnter * call v:lua.require'nvim.spellfile'.get('",
                lang,
                b"')|set spell",
            ],
        );
        do_cmdline_cmd(pattern(&command));
    } else {
        let encoding = characters::encoding_bytes();
        smsg_fmt(
            0,
            b"Warning: Cannot find word list \"%s.%s.spl\" or \"%s.ascii.spl\"",
            &[
                FormatArg::Bytes(lang),
                FormatArg::Bytes(&encoding),
                FormatArg::Bytes(lang),
            ],
        );
    }
}

/// Names the window and its buffer across autocommands, which can delete both.
struct ParsedWindow {
    window: i32,
    buffer: Option<i32>,
}
impl ParsedWindow {
    fn new(window: LiveWindow<'_>) -> Self {
        Self {
            window: window.handle(),
            buffer: window.buffer().map(LiveBuffer::number),
        }
    }
    fn exists(&self) -> bool {
        let buffer = |number| live_state::buffers().any(|b| b.number() == number);
        self.buffer.is_some_and(buffer)
            && reovim_base::window_store::by_handle(self.window).is_some()
    }
}

/// Where a region code is. nvim keeps a pointer into the name buffer, which the next name overwrites,
/// so "en_us,en_ca" compares a region with itself.
#[derive(Clone, Copy)]
enum RegionAt {
    Name(usize),
    FileName,
}

/// The part of `'spelllang'` or `'spellfile'` that is looked up.
struct PartName {
    text: [u8; 255],
    file_region: [u8; 3],
}
impl PartName {
    fn cstr(&self) -> &CStr {
        CStr::from_bytes_until_nul(&self.text).unwrap_or_default()
    }
    fn bytes(&self) -> &[u8] {
        self.cstr().to_bytes()
    }
    /// Overwrites the start of the buffer and keeps what is behind the terminating NUL.
    fn set(&mut self, name: &[u8]) {
        let len = name.len().min(self.text.len() - 1);
        self.text[..len].copy_from_slice(&name[..len]);
        self.text[len] = 0;
    }
    /// The buffer from the region code on: the code is the first two bytes.
    fn region(&self, at: RegionAt) -> &[u8] {
        match at {
            RegionAt::Name(offset) => &self.text[offset..],
            RegionAt::FileName => &self.file_region,
        }
    }
    fn region_text(&self, at: RegionAt) -> &[u8] {
        CStr::from_bytes_until_nul(self.region(at))
            .unwrap_or_default()
            .to_bytes()
    }
    /// Takes the region out of "en_us" or "path/en_us.utf-8.spl"; `len` is the length of the name.
    fn split_region(&mut self, len: usize, is_file: bool) -> Option<RegionAt> {
        if is_file {
            let tail = len - file_tail(self.bytes()).len();
            let (at, code) = find_spl_filename_region(&self.text[tail..len])?;
            self.file_region[..2].copy_from_slice(&code);
            self.text.copy_within(tail + at + 3..=len, tail + at);
            Some(RegionAt::FileName)
        } else if len > 3 && self.text[len - 3] == b'_' {
            self.text[len - 3] = 0;
            Some(RegionAt::Name(len - 2))
        } else {
            None
        }
    }
}

fn file_tail(path: &[u8]) -> &[u8] {
    tail_bytes(path, HOST_PATH_FLAGS, |b| b.is_ascii_alphabetic())
}

/// Takes the next comma separated part off `list`; returns its length in `out`.
pub(crate) fn next_part(list: &mut &[u8], out: &mut [u8]) -> usize {
    let (len, used) = text::copy_option_part_bytes(list, b",", out);
    *list = &list[used..];
    *list = &list[text::skip_to_option_part_offset(list)..];
    len
}

fn has_spl_extension_bytes(name: &[u8], ignore_case: bool) -> bool {
    let Some(ext) = name
        .len()
        .checked_sub(4)
        .filter(|&prefix| prefix > 0)
        .map(|i| &name[i..])
    else {
        return false;
    };
    if ignore_case {
        ext.eq_ignore_ascii_case(b".spl")
    } else {
        ext == b".spl"
    }
}

fn has_spl_extension(name: &CStr) -> bool {
    has_spl_extension_bytes(name.to_bytes(), FILEIGNORECASE.get())
}

/// The languages `parse` found so far, and what it knows about the regions.
struct Collector {
    languages: Vec<(SpellFile, i32)>,
    name: PartName,
    use_region: Option<RegionAt>,
    dont_use_region: bool,
    nobreak: bool,
}

impl Collector {
    fn new(window: LiveWindow<'_>) -> Self {
        let mut block = SpellBlock::of_window(window);
        block.clear_midwords();
        block.set_cjk(false);
        Self {
            languages: Vec::new(),
            name: PartName {
                text: [0; 255],
                file_region: [0; 3],
            },
            use_region: None,
            dont_use_region: false,
            nobreak: false,
        }
    }

    /// Adds `file`; returns whether its language has no word breaks.
    fn add(&mut self, window: LiveWindow<'_>, file: SpellFile, region: i32) -> bool {
        self.languages.push((file, region));
        let nobreak = file.read(|slang| {
            if let Some(midword) = slang.sl_midword.as_deref() {
                // Looked up each time: an autocommand can have given the window another block.
                SpellBlock::of_window(window).add_midwords(midword);
            }
            slang.sl_nobreak
        });
        nobreak.unwrap_or(false)
    }

    /// The last spell file loaded before `newer` for the language or file that `self.name` holds.
    fn loaded(&self, newer: Option<SpellFile>, is_file: bool) -> Option<SpellFile> {
        let name = self.name.cstr();
        let wanted = |slang: &Slang| {
            if is_file {
                return is_from(slang, name);
            }
            let (name, other) = (name.to_bytes(), slang.name_bytes());
            name == other || case_equal(name, other, usize::MAX)
        };
        match newer {
            Some(newer) => newer.find_older(wanted),
            None => SpellFile::find(wanted),
        }
    }

    /// Adds the languages of one part of `'spelllang'`, which `self.name` holds. `asked` and `warned`:
    /// an earlier visit of this part ran the autocommands, or gave the warning about the region.
    fn add_language(
        &mut self,
        window: LiveWindow<'_>,
        len: usize,
        asked: bool,
        warned: bool,
    ) -> Result<(), Interrupted> {
        let is_file =
            CStr::from_bytes_with_nul(&self.name.text[..=len]).is_ok_and(has_spl_extension);
        let region = self.name.split_region(len, is_file);
        match (region, self.use_region) {
            (None, _) => self.dont_use_region = true,
            (Some(new), Some(old)) if self.name.region_text(new) != self.name.region_text(old) => {
                self.dont_use_region = true;
            }
            _ => {}
        }
        self.use_region = region.or(self.use_region);

        let mut next = self.loaded(None, is_file);
        if next.is_none() {
            if is_file {
                let name = self.name.cstr();
                if SpellFile::load(name, name, false).is_none() {
                    self.name.set(b"");
                }
            } else {
                let target = ParsedWindow::new(window);
                load(self.name.cstr(), asked);
                if !target.exists() {
                    return Err(Interrupted::WindowGone);
                }
                if !self.languages.iter().all(|(file, _)| file.is_live()) {
                    return Err(Interrupted::FilesFreed);
                }
            }
            next = self.loaded(None, is_file);
        }
        while let Some(file) = next {
            if let Some(mask) = self.region_mask(file, region, is_file, warned) {
                self.nobreak |= self.add(window, file, mask);
            }
            next = self.loaded(next, is_file);
        }
        Ok(())
    }

    /// The regions of `file` to accept words from; `None` leaves the language out.
    fn region_mask(
        &self,
        file: SpellFile,
        region: Option<RegionAt>,
        is_file: bool,
        warned: bool,
    ) -> Option<i32> {
        let Some(region) = region.filter(|_| !is_file) else {
            return Some(REGION_ALL);
        };
        let (regions, is_add) = file.read(|slang| (slang.sl_regions, slang.sl_add))?;
        match dictionary::match_region_code(&regions, self.name.region(region)) {
            REGION_ALL if is_add => (regions[0] == 0).then_some(REGION_ALL),
            REGION_ALL => {
                if !warned {
                    smsg_fmt(
                        0,
                        b"Warning: region %s not supported",
                        &[FormatArg::Bytes(self.name.region_text(region))],
                    );
                }
                Some(REGION_ALL)
            }
            found => Some(1 << found),
        }
    }

    /// Adds the word list in `path`, which is known as `name` when it is not loaded yet.
    fn add_word_list(&mut self, window: LiveWindow<'_>, path: &CStr, name: &[u8], stem_len: usize) {
        let loaded = SpellFile::find(|slang| is_from(slang, path));
        let file = loaded.or_else(|| {
            self.name.set(name);
            if let Some(end) = self.name.text.get_mut(stem_len) {
                *end = 0;
            }
            let file = SpellFile::load(path, self.name.cstr(), true);
            match file {
                Some(file) if self.nobreak => {
                    file.change(|slang| slang.sl_nobreak = true);
                }
                Some(_) => {}
                None => self.name.set(b""),
            }
            file
        });
        let Some(file) = file else { return };
        let Some(regions) = file.read(|slang| slang.sl_regions) else {
            return;
        };
        let mask = match self.use_region.filter(|_| !self.dont_use_region) {
            None => REGION_ALL,
            Some(at) => match dictionary::match_region_code(&regions, self.name.region(at)) {
                REGION_ALL if regions[0] != 0 => return,
                REGION_ALL => REGION_ALL,
                found => 1 << found,
            },
        };
        self.add(window, file, mask);
    }
}

/// What a SpellFileMissing autocommand did to the languages under construction.
enum Interrupted {
    WindowGone,
    /// `:set encoding` freed the spell files collected so far.
    FilesFreed,
}

/// Collects the languages of `spelllang`. When an autocommand frees the spell files it starts again;
/// the parts visited before that give no second warning or autocommand, so this ends.
fn collect_languages(window: LiveWindow<'_>, spelllang: &[u8]) -> Option<Collector> {
    let mut unvisited = spelllang.len();
    'restart: loop {
        let mut found = Collector::new(window);
        let mut rest = spelllang;
        while !rest.is_empty() {
            let asked = rest.len() > unvisited;
            let len = next_part(&mut rest, &mut found.name.text[..254]);
            let name = &found.name.text[..len];
            if !is_valid_language(name) {
                continue;
            }
            if name == b"cjk" {
                SpellBlock::of_window(window).set_cjk(true);
                continue;
            }
            match found.add_language(window, len, asked, rest.len() > unvisited) {
                Ok(()) => {}
                Err(Interrupted::WindowGone) => return None,
                Err(Interrupted::FilesFreed) => {
                    unvisited = rest.len();
                    continue 'restart;
                }
            }
        }
        return Some(found);
    }
}

fn parse_languages(window: LiveWindow<'_>) -> Option<&'static CStr> {
    let spelllang = SpellBlock::of_window(window).spelllang().to_vec();
    let Some(mut found) = collect_languages(window, &spelllang) else {
        return Some(c"E797: SpellFileMissing autocommand deleted buffer");
    };
    if dictionary::has_int_wordlist() {
        let mut path = [0u8; 4096];
        dictionary::wordlist_filename(&mut path);
        let name = b"internal wordlist";
        let path = CStr::from_bytes_until_nul(&path).unwrap_or_default();
        found.add_word_list(window, path, name, name.len());
    }
    // nvim takes 'spellfile' of the current window, also when it parses for another one.
    let spellfile = SpellBlock::current().spellfile().to_vec();
    let mut rest = spellfile.as_slice();
    while !rest.is_empty() {
        let mut path = [0u8; 4096];
        let len = next_part(&mut rest, &mut path[..4092]);
        path[len..len + 5].copy_from_slice(b".spl\0");
        let path = CStr::from_bytes_until_nul(&path).unwrap_or_default();
        let is_known = |&(file, _): &(SpellFile, i32)| file.read(|slang| is_from(slang, path));
        if !found
            .languages
            .iter()
            .filter_map(is_known)
            .any(|known| known)
        {
            let name = file_tail(path.to_bytes());
            found.add_word_list(window, path, name, stem_before_dot_len(name));
        }
    }
    SpellBlock::of_window(window).set_languages(&spell_files::entries(&found.languages));
    redraw_later(window, UPD_NOT_VALID);
    None
}

/// Loads the languages of `'spelllang'` for `window`; returns the error message when that fails.
pub fn parse(window: LiveWindow<'_>) -> Option<&'static CStr> {
    // Loading a spell file can run autocommands that set 'spelllang'.
    if PARSING.swap(true, Ordering::Relaxed) {
        return None;
    }
    let error = parse_languages(window);
    PARSING.store(false, Ordering::Relaxed);
    error
}

fn message_ptr(message: Option<&'static CStr>) -> *mut u8 {
    message.map_or(ptr::null_mut(), |text| text.as_ptr().cast_mut().cast())
}

fn option() -> Option<&'static CStr> {
    let curbuf = live_state::current_buffer();
    live_state::windows()
        .find(|w| w.buffer() == curbuf && w.read(win::SPELL) != 0)
        .and_then(parse)
}

/// Compiles `'spellcapcheck'` of `block`; keeps the old program when the pattern is not valid.
fn compile(mut block: SpellBlock<'_>) -> Option<&'static CStr> {
    let mut program = ptr::null_mut();
    if !block.cap_pattern().is_empty() {
        let mut pattern = [b"^", block.cap_pattern(), b"\0"].concat();
        // SAFETY: `pattern` is NUL-terminated.
        program = unsafe { vim_regcomp(pattern.as_mut_ptr(), RE_MAGIC) };
        if program.is_null() {
            return Some(c"E474: Invalid argument");
        }
    }
    let old = block.replace_cap_program(program);
    // SAFETY: the block owned `old`, which is null or came from `vim_regcomp`.
    unsafe { regex_free_program(old) };
    None
}

/// # Safety
/// `w` is null or a live window; main thread only.
pub unsafe extern "C-unwind" fn reovim_spell_language_parse(w: *mut c_void) -> *mut u8 {
    // SAFETY: the caller guarantees it.
    message_ptr(unsafe { LiveWindow::from_raw(w) }.and_then(parse))
}
pub use reovim_spell_language_parse as reovim_spell_language_parse_direct;

pub extern "C-unwind" fn reovim_spell_language_option() -> *const u8 {
    message_ptr(option())
}
/// # Safety
/// `s` is null or a live `synblock_T`; main thread only.
pub unsafe extern "C-unwind" fn reovim_spell_language_compile(s: *mut c_void) -> *const u8 {
    // SAFETY: the caller guarantees it.
    message_ptr(unsafe { SpellBlock::from_raw(s) }.and_then(compile))
}
/// Pure Safe Rust extractor for a 2-letter `_XX` region suffix inside a `.spl` filename tail.
/// Returns `(underscore_index, [reg0, reg1])` when the first `_` is followed by exactly two ASCII
/// letters not followed by a third ASCII letter.
pub fn find_spl_filename_region(tail: &[u8]) -> Option<(usize, [u8; 2])> {
    let pos = tail.iter().position(|&b| b == b'_')?;
    let r0 = *tail.get(pos + 1)?;
    let r1 = *tail.get(pos + 2)?;
    let after = tail.get(pos + 3).copied().unwrap_or(0);
    if r0.is_ascii_alphabetic() && r1.is_ascii_alphabetic() && !after.is_ascii_alphabetic() {
        Some((pos, [r0, r1]))
    } else {
        None
    }
}

/// Pure Safe Rust length of the filename stem before the first `.` byte.
pub fn stem_before_dot_len(name: &[u8]) -> usize {
    name.iter().position(|&b| b == b'.').unwrap_or(name.len())
}

#[cfg(test)]
mod spell_language_safe_tests {
    use super::{
        PartName, RegionAt, find_spl_filename_region, has_spl_extension_bytes, next_part,
        stem_before_dot_len,
    };

    #[test]
    fn spl_filename_region_and_dot_stem_parse_safely() {
        assert_eq!(
            find_spl_filename_region(b"en_us.utf-8.spl"),
            Some((2, *b"us"))
        );
        assert_eq!(find_spl_filename_region(b"de_20.utf-8.spl"), None);
        assert_eq!(find_spl_filename_region(b"en_usa.utf-8.spl"), None);
        assert_eq!(find_spl_filename_region(b"en.utf-8.spl"), None);
        assert_eq!(find_spl_filename_region(b"en_us"), Some((2, *b"us")));
        assert_eq!(find_spl_filename_region(b"en_u"), None);

        assert_eq!(stem_before_dot_len(b"en.utf-8.spl"), 2);
        assert_eq!(stem_before_dot_len(b".hidden"), 0);
        assert_eq!(stem_before_dot_len(b"plain"), 5);
    }

    fn part_name(text: &[u8]) -> PartName {
        let mut name = PartName {
            text: [0; 255],
            file_region: [0; 3],
        };
        name.set(text);
        name
    }

    #[test]
    fn spelllang_parts_split_into_name_and_region() {
        let mut name = part_name(b"en_us");
        let region = name.split_region(5, false).unwrap();
        assert_eq!(
            (name.bytes(), name.region_text(region)),
            (&b"en"[..], &b"us"[..])
        );
        // A region of an earlier part is read from the text of the later one, like in nvim.
        name.set(b"de_at");
        assert_eq!(name.region_text(region), b"at");
        assert!(part_name(b"en").split_region(2, false).is_none());

        let path = b"a_b/en_us.utf-8.spl";
        let mut name = part_name(path);
        let region = name.split_region(path.len(), true).unwrap();
        assert!(matches!(region, RegionAt::FileName));
        assert_eq!(name.bytes(), b"a_b/en.utf-8.spl");
        assert_eq!(name.region_text(region), b"us");
    }

    #[test]
    fn next_part_walks_a_comma_separated_list() {
        let (mut list, mut out) = (&b"en, de\\,x,,cjk"[..], [0u8; 254]);
        let mut parts = Vec::new();
        while !list.is_empty() {
            let len = next_part(&mut list, &mut out);
            parts.push(out[..len].to_vec());
        }
        assert_eq!(parts, [&b"en"[..], b"de,x", b"", b"cjk"]);
    }

    #[test]
    fn has_spl_extension_matches_case_setting_and_requires_prefix() {
        assert!(has_spl_extension_bytes(b"en.utf-8.spl", false));
        assert!(has_spl_extension_bytes(b"a.spl", false));
        assert!(!has_spl_extension_bytes(b"a.SPL", false));
        assert!(has_spl_extension_bytes(b"a.SPL", true));
        assert!(!has_spl_extension_bytes(b".spl", false));
        assert!(!has_spl_extension_bytes(b".spl", true));
        assert!(!has_spl_extension_bytes(b"spl", true));
        assert!(!has_spl_extension_bytes(b"", true));
    }
}
