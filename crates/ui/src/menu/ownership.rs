//! The menu tree: every menu is counted, a level holds its menus in display order.
//!
//! No level is borrowed while a menu is shown, an error is given or the entry runs: each of these can
//! run user code that changes the tree. A caller takes the menu itself (`Rc<Menu>`) out of the level,
//! so that one that is removed in the middle stays readable to who still uses it.
use super::translation;
use core::{
    cell::{Cell, RefCell},
    ffi::CStr,
    mem::ManuallyDrop,
};
use std::{ffi::CString, rc::Rc};

/// The menus next to each other below one menu, or at the top.
pub(crate) struct Level(RefCell<Vec<Rc<Menu>>>);

/// The keys a menu types in one mode.
#[derive(Clone)]
pub(crate) struct Mapping {
    pub(crate) keys: Rc<[u8]>,
    pub(crate) noremap: i32,
    pub(crate) silent: bool,
}

pub struct Menu {
    pub(crate) modes: Cell<i32>,
    pub(crate) enabled: Cell<i32>,
    name: Box<[u8]>,
    displayed: Box<CStr>,
    /// The name and the displayed text before the translation, when there was one.
    english: Option<(Box<[u8]>, Box<CStr>)>,
    pub(crate) mnemonic: i32,
    accelerator: Option<Box<[u8]>>,
    pub(crate) priority: i32,
    /// By mode; a mode that was never defined, or a submenu, has none.
    mappings: [RefCell<Option<Mapping>>; 8],
    pub(crate) children: Level,
    /// [`MenuPart::key`] of the name, the displayed text and their English forms.
    keys: [u32; 4],
}
/// A component of a menu path to look for among sibling menus.
pub(crate) struct MenuPart<'a> {
    text: &'a [u8],
    key: u32,
}
impl<'a> MenuPart<'a> {
    pub(crate) fn new(text: &'a [u8]) -> Self {
        // FNV-1a over what `menu_namecmp_bytes` compares: the text in front of a TAB.
        let key = text
            .iter()
            .take_while(|&&byte| byte != b'\t')
            .fold(0x811c_9dc5_u32, |key, &byte| {
                (key ^ u32::from(byte)).wrapping_mul(0x0100_0193)
            });
        Self { text, key }
    }
}
std::thread_local! {
    /// The top of the tree. Not taken down when the editor ends.
    static ROOT_MENUS: ManuallyDrop<Level> = const { ManuallyDrop::new(Level::new()) };
}
/// Runs `f` on the level of the top menus.
pub(crate) fn with_root_menus<R>(f: impl FnOnce(&Level) -> R) -> R {
    ROOT_MENUS.with(|root| f(root))
}
impl Level {
    const fn new() -> Self {
        Self(RefCell::new(Vec::new()))
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.0.borrow().is_empty()
    }
    pub(crate) fn first(&self) -> Option<Rc<Menu>> {
        self.0.borrow().first().cloned()
    }
    /// The menus that are here now, in display order.
    pub(crate) fn menus(&self) -> Vec<Rc<Menu>> {
        self.0.borrow().clone()
    }
    /// The first menu that `part` of a menu path names.
    pub(crate) fn find(&self, part: &[u8]) -> Option<Rc<Menu>> {
        let part = MenuPart::new(part);
        let menus = self.0.borrow();
        menus.iter().find(|menu| menu.matches(&part)).cloned()
    }
    /// The first menu that one of `names` names, or the place for a new one of `priority`: behind the
    /// last menu that is not of a higher priority. `counts` tells which menus take part in that.
    pub(crate) fn find_or_place(
        &self,
        names: &[MenuPart<'_>],
        priority: i32,
        counts: impl Fn(&Menu) -> bool,
    ) -> Result<Rc<Menu>, usize> {
        let mut place = 0;
        for (index, menu) in self.0.borrow().iter().enumerate() {
            if names.iter().any(|name| menu.matches(name)) {
                return Ok(Rc::clone(menu));
            }
            if menu.priority <= priority && counts(menu) {
                place = index + 1;
            }
        }
        Err(place)
    }
    pub(crate) fn insert(&self, place: usize, menu: Rc<Menu>) {
        self.0.borrow_mut().insert(place, menu);
    }
    /// Takes `menu` out. False when it is not here.
    pub(crate) fn remove(&self, menu: &Rc<Menu>) -> bool {
        let mut menus = self.0.borrow_mut();
        let place = menus.iter().position(|other| Rc::ptr_eq(other, menu));
        place.map(|place| menus.remove(place)).is_some()
    }
    /// Drops the menus for which `keep` is false. `keep` must not touch this level.
    pub(crate) fn retain(&self, mut keep: impl FnMut(&Menu) -> bool) {
        self.0.borrow_mut().retain(|menu| keep(menu));
    }
}
/// `text` up to its NUL.
fn c_text(mut text: Vec<u8>) -> Box<CStr> {
    text.truncate(
        text.iter()
            .position(|&byte| byte == 0)
            .unwrap_or(text.len()),
    );
    CString::new(text).unwrap_or_default().into_boxed_c_str()
}
impl Menu {
    /// A menu for the menu text `name`, enabled in all modes, without mappings and submenus. `english`
    /// is the text that `name` is the translation of.
    pub(crate) fn new(name: &[u8], english: Option<&[u8]>, modes: i32, priority: i32) -> Self {
        let (displayed, mnemonic, accelerator) = parse_menu_text_bytes(name);
        let displayed = c_text(displayed);
        let english = english.map(|english| {
            let displayed = c_text(parse_menu_text_bytes(english).0);
            (Box::from(english), displayed)
        });
        let key = |text: &[u8]| MenuPart::new(text).key;
        let mut keys = [key(name), key(displayed.to_bytes()), 0, 0];
        if let Some((name, displayed)) = &english {
            (keys[2], keys[3]) = (key(name), key(displayed.to_bytes()));
        }
        Self {
            modes: Cell::new(modes),
            enabled: Cell::new(127),
            name: Box::from(name),
            displayed,
            english,
            mnemonic: mnemonic.unwrap_or(0),
            accelerator: accelerator.map(Box::from),
            priority,
            mappings: [const { RefCell::new(None) }; 8],
            children: Level::new(),
            keys,
        }
    }
    /// The menu text, a component of the menu path.
    pub(crate) fn name_bytes(&self) -> &[u8] {
        &self.name
    }
    pub(crate) fn displayed(&self) -> &CStr {
        &self.displayed
    }
    /// The displayed text before the translation, when the name was translated.
    pub(crate) fn english_displayed(&self) -> Option<&CStr> {
        self.english.as_ref().map(|(_, displayed)| &**displayed)
    }
    pub(crate) fn accelerator_bytes(&self) -> Option<&[u8]> {
        self.accelerator.as_deref()
    }
    /// What the menu types in the mode of slot `index`.
    pub(crate) fn mapping(&self, index: usize) -> Option<Mapping> {
        self.mappings.get(index)?.borrow().clone()
    }
    pub(crate) fn set_mapping(&self, index: usize, mapping: Option<Mapping>) {
        self.mappings[index].replace(mapping);
    }
    pub(crate) fn has_children(&self) -> bool {
        !self.children.is_empty()
    }
    /// Whether one menu path component names this menu (translated, displayed or English
    /// spelling, ignoring any `<Tab>` accelerator text).
    pub(crate) fn matches(&self, part: &MenuPart<'_>) -> bool {
        self.keys.contains(&part.key) && self.has_name(part.text)
    }
    fn has_name(&self, part: &[u8]) -> bool {
        let english = self.english.as_ref();
        super::menu_name_equal_bytes(
            part,
            &self.name,
            self.displayed.to_bytes(),
            english.map(|(name, displayed)| (&**name, displayed.to_bytes())),
        )
    }
}
/// Splits a menu path at its unescaped dots and drops the backslash and CTRL-V escapes, as
/// `menu_name_skip` did part by part. A trailing dot ends the path; inner empty parts stay.
pub(crate) fn menu_path_parts(path: &[u8]) -> Vec<Vec<u8>> {
    let mut rest = path.split(|&b| b == 0).next().unwrap_or_default();
    let arabic = crate::value::mbyte::arabic_shaping();
    let mut parts = Vec::new();
    while !rest.is_empty() {
        let (part, end) = unescape_part(rest, b"\\\x16", arabic);
        parts.push(part);
        rest = rest.get(end + 1..).unwrap_or_default();
    }
    parts
}
/// The menu name `text` with the backslashes of its first path part removed (the rest kept
/// as is), up to its NUL.
pub(crate) fn menu_unescape_name(text: &[u8]) -> Vec<u8> {
    let text = text.split(|&b| b == 0).next().unwrap_or_default();
    let (mut name, end) = unescape_part(text, b"\\", crate::value::mbyte::arabic_shaping());
    name.extend_from_slice(&text[end..]);
    name
}
/// The length of the character cluster at the start of `text`, which is not empty.
pub(super) fn character_len(text: &[u8], arabic: bool) -> usize {
    match text {
        [a, b, ..] if *a < 0x80 && *b < 0x80 => 1,
        _ => crate::grapheme::cluster_len_slice::<false>(text, arabic, |a, b, state| {
            crate::utf8proc::grapheme_break_stateful(a, b, Some(state))
        })
        .clamp(1, text.len()),
    }
}
/// The first part of `text` up to an unescaped dot, without its `escapes` bytes, and the index
/// of that dot (or `text.len()`). An escape keeps the whole character cluster after it.
fn unescape_part(text: &[u8], escapes: &[u8], arabic: bool) -> (Vec<u8>, usize) {
    let mut part = Vec::new();
    let mut at = 0;
    while let Some(&byte) = text.get(at)
        && byte != b'.'
    {
        if escapes.contains(&byte) {
            at += 1;
            if at == text.len() {
                break;
            }
        }
        let rest = &text[at..];
        let len = character_len(rest, arabic);
        part.extend_from_slice(&rest[..len]);
        at += len;
    }
    (part, at)
}
/// Pure Safe Rust parser for menu item text (`menu_text`):
/// splits on the first `\t` into `(displayed_without_ampersands, mnemonic, accelerator)`.
/// Matches Neovim's `&` unescaping: `&&` emits a literal `&` without setting mnemonic,
/// `&x` emits `x` and records `x` as the mnemonic, and a trailing `&` is kept literally.
pub(crate) fn parse_menu_text_bytes(input: &[u8]) -> (Vec<u8>, Option<i32>, Option<&[u8]>) {
    let (head, accelerator) = match input.iter().position(|&b| b == b'\t') {
        Some(tab) => (&input[..tab], Some(&input[tab + 1..])),
        None => (input, None),
    };
    let mut displayed = Vec::with_capacity(head.len());
    let mut mnemonic = None;
    let mut i = 0usize;
    while i < head.len() {
        if head[i] == b'&' && i + 1 < head.len() {
            let next = head[i + 1];
            if next != b'&' {
                mnemonic = Some(i32::from(next));
            }
            displayed.push(next);
            i += 2;
        } else {
            displayed.push(head[i]);
            i += 1;
        }
    }
    (displayed, mnemonic, accelerator)
}

/// Pure Safe Rust builder for mode-specific `PopUp` menu names: inserts `mode` at byte offset 5.
pub(crate) fn build_popup_mode_name(name: &[u8], mode: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(name.len().max(5) + mode.len());
    let prefix_len = name.len().min(5);
    out.extend_from_slice(&name[..prefix_len]);
    if name.len() < 5 {
        out.resize(5, 0);
    }
    out.extend_from_slice(mode);
    if name.len() > 5 {
        out.extend_from_slice(&name[5..]);
    }
    out
}

/// The translation of the menu text `name`, looked up as it is and without its ampersands.
pub(crate) fn translated_name(name: &[u8]) -> Option<Vec<u8>> {
    translation::lookup_translation(name, || parse_menu_text_bytes(name).0)
}

#[cfg(test)]
mod ownership_safe_tests {
    use super::{Level, Menu, MenuPart, build_popup_mode_name, parse_menu_text_bytes};
    use crate::menu::tree::{MenuLockGuard, is_menus_locked};

    #[test]
    fn parse_menu_text_handles_mnemonic_escaped_ampersand_and_accelerator() {
        assert_eq!(
            parse_menu_text_bytes(b"&File\tCtrl+F"),
            (
                b"File".to_vec(),
                Some(i32::from(b'F')),
                Some(&b"Ctrl+F"[..])
            )
        );
        // Escaped `&&` emits literal `&` and does not set mnemonic.
        assert_eq!(
            parse_menu_text_bytes(b"Cut && &Paste"),
            (b"Cut & Paste".to_vec(), Some(i32::from(b'P')), None)
        );
        // Trailing `&` is preserved literally.
        assert_eq!(
            parse_menu_text_bytes(b"End&"),
            (b"End&".to_vec(), None, None)
        );
    }

    #[test]
    fn a_new_menu_stands_behind_those_of_its_priority_and_survives_its_removal() {
        let level = Level::new();
        for (name, priority) in [("First", 10), ("Last", 90), ("Mid", 50), ("Second", 10)] {
            let part = [MenuPart::new(name.as_bytes())];
            let place = level.find_or_place(&part, priority, |_| true).err();
            let menu = Menu::new(name.as_bytes(), None, 1, priority);
            level.insert(place.expect("a new name"), menu.into());
        }
        let names = |level: &Level| -> Vec<Vec<u8>> {
            let menus = level.menus();
            menus
                .iter()
                .map(|menu| menu.name_bytes().to_vec())
                .collect()
        };
        assert_eq!(names(&level), [&b"First"[..], b"Second", b"Mid", b"Last"]);

        let mid = level
            .find(b"Mid\tCtrl+M")
            .expect("found without its accelerator");
        assert!(level.remove(&mid));
        assert!(!level.remove(&mid));
        assert_eq!(mid.displayed(), c"Mid");
        level.retain(|menu| menu.priority > 10);
        assert_eq!(names(&level), [b"Last"]);
    }

    #[test]
    fn a_translated_menu_answers_to_both_names() {
        let menu = Menu::new(b"&Datei\tD", Some(b"&File"), 1, 500);
        assert_eq!(menu.mnemonic, i32::from(b'D'));
        assert_eq!(menu.accelerator_bytes(), Some(&b"D"[..]));
        assert_eq!(menu.english_displayed(), Some(c"File"));
        for name in [&b"&Datei"[..], b"Datei", b"&File", b"File"] {
            assert!(menu.matches(&MenuPart::new(name)));
        }
        assert!(!menu.matches(&MenuPart::new(b"Dat")));
    }

    #[test]
    fn build_popup_mode_name_inserts_mode_at_offset_five() {
        assert_eq!(build_popup_mode_name(b"PopUp.Paste", b"n"), b"PopUpn.Paste");
        assert_eq!(build_popup_mode_name(b"PopUp", b"tl"), b"PopUptl");
    }

    #[test]
    fn menu_lock_guard_restores_on_unwind() {
        assert!(!is_menus_locked());
        let _ = std::panic::catch_unwind(|| {
            let _guard = MenuLockGuard::enter();
            assert!(is_menus_locked());
            panic!("simulated menu display panic");
        });
        assert!(!is_menus_locked());
    }
}
