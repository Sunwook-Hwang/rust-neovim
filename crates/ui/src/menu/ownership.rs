//! Menu string allocation, translations and alias-aware destruction.
use super::translation;
use core::{ffi::CStr, ptr};
#[repr(C)]
pub struct Menu {
    pub modes: i32,
    pub enabled: i32,
    pub name: *mut u8,
    pub displayed: *mut u8,
    pub english: *mut u8,
    pub english_displayed: *mut u8,
    pub mnemonic: i32,
    pub accelerator: *mut u8,
    pub priority: i32,
    pub strings: [*mut u8; 8],
    pub noremap: [i32; 8],
    pub silent: [bool; 8],
    pub children: *mut Menu,
    pub parent: *mut Menu,
    pub next: *mut Menu,
    /// [`MenuPart::key`] of the name, the displayed text and their English forms.
    pub keys: [u32; 4],
}
impl Default for Menu {
    fn default() -> Self {
        Self {
            modes: 0,
            enabled: 0,
            name: ptr::null_mut(),
            displayed: ptr::null_mut(),
            english: ptr::null_mut(),
            english_displayed: ptr::null_mut(),
            mnemonic: 0,
            accelerator: ptr::null_mut(),
            priority: 0,
            strings: [ptr::null_mut(); 8],
            noremap: [0; 8],
            silent: [false; 8],
            children: ptr::null_mut(),
            parent: ptr::null_mut(),
            next: ptr::null_mut(),
            keys: [0; 4],
        }
    }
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
/// Whether a menu is the one that `part` of a menu path names, for a search in a sibling list.
pub(crate) fn named(part: &[u8]) -> impl Fn(&&Menu) -> bool + '_ {
    let part = MenuPart::new(part);
    move |menu| menu.matches(&part)
}
/// The menus of one sibling list, following `next` from its first node.
pub(crate) struct Siblings<'a> {
    next: *mut Menu,
    _tree: core::marker::PhantomData<&'a Menu>,
}
impl<'a> Iterator for Siblings<'a> {
    type Item = &'a Menu;
    fn next(&mut self) -> Option<&'a Menu> {
        // SAFETY: Tree links are null or point at live nodes of the same tree, which the borrow
        // this iterator came from keeps alive and unchanged.
        let menu = unsafe { self.next.as_ref() }?;
        self.next = menu.next;
        Some(menu)
    }
}
/// The menus of one sibling list, mutably. Their links are not changed through it.
pub(crate) struct SiblingsMut<'a> {
    next: *mut Menu,
    _tree: core::marker::PhantomData<&'a mut Menu>,
}
impl<'a> Iterator for SiblingsMut<'a> {
    type Item = &'a mut Menu;
    fn next(&mut self) -> Option<&'a mut Menu> {
        // SAFETY: Tree links are null or point at distinct live nodes, each yielded once, which
        // the exclusive borrow this iterator came from keeps alive and unlinked.
        let menu = unsafe { self.next.as_mut() }?;
        self.next = menu.next;
        Some(menu)
    }
}
impl<'a> SiblingsMut<'a> {
    /// `first` and the menus after it in its sibling list.
    pub(crate) fn from_first(first: Option<&'a mut Menu>) -> Self {
        Self {
            next: first.map_or(ptr::null_mut(), ptr::from_mut),
            _tree: core::marker::PhantomData,
        }
    }
}
impl Menu {
    /// The submenus and items of this menu, mutably.
    pub(crate) fn children_mut(&mut self) -> SiblingsMut<'_> {
        SiblingsMut {
            next: self.children,
            _tree: core::marker::PhantomData,
        }
    }
    /// The submenus and items of this menu, in display order.
    pub(crate) fn children(&self) -> Siblings<'_> {
        Siblings {
            next: self.children,
            _tree: core::marker::PhantomData,
        }
    }
    /// The menu path component (`name` is always set on a tree node).
    pub(crate) fn name_bytes(&self) -> &[u8] {
        // SAFETY: Tree nodes own a NUL-terminated `name` for their whole life.
        unsafe { CStr::from_ptr(self.name.cast()) }.to_bytes()
    }
    /// The displayed text, when the node has one.
    pub(crate) fn displayed_cstr(&self) -> Option<&CStr> {
        // SAFETY: A non-null `displayed` is a NUL-terminated string owned by the node.
        (!self.displayed.is_null()).then(|| unsafe { CStr::from_ptr(self.displayed.cast()) })
    }
    /// The accelerator text, when the node has one.
    pub(crate) fn accelerator_bytes(&self) -> Option<&[u8]> {
        // SAFETY: A non-null `accelerator` is a NUL-terminated string owned by the node.
        (!self.accelerator.is_null())
            .then(|| unsafe { CStr::from_ptr(self.accelerator.cast()) }.to_bytes())
    }
    /// The command string for mode slot `index`, or empty when unset/out of range.
    pub(crate) fn string_bytes(&self, index: usize) -> &[u8] {
        let Some(&ptr) = self.strings.get(index) else {
            return &[];
        };
        if ptr.is_null() {
            return &[];
        }
        // SAFETY: Each non-null `strings[index]` is a NUL-terminated string owned by the node.
        unsafe { CStr::from_ptr(ptr.cast()) }.to_bytes()
    }
}
impl Menu {
    /// The first submenu or item of this menu.
    pub(crate) fn first_child(&self) -> Option<&Menu> {
        self.children().next()
    }
    pub(crate) fn has_children(&self) -> bool {
        !self.children.is_null()
    }
    /// Whether one menu path component names this menu (translated, displayed or English
    /// spelling, ignoring any `<Tab>` accelerator text).
    pub(crate) fn matches(&self, part: &MenuPart<'_>) -> bool {
        self.keys.contains(&part.key) && self.has_name(part.text)
    }
    /// Notes the keys of the names, which stay the same for the life of the menu.
    pub(crate) fn set_keys(&mut self) {
        let key = |text: &[u8]| MenuPart::new(text).key;
        let displayed = self.displayed_cstr().map_or(&[][..], CStr::to_bytes);
        let mut keys = [key(self.name_bytes()), key(displayed), 0, 0];
        if let Some((english, displayed)) = self.english_bytes() {
            (keys[2], keys[3]) = (key(english), key(displayed));
        }
        self.keys = keys;
    }
    pub(crate) fn english_bytes(&self) -> Option<(&[u8], &[u8])> {
        (!self.english.is_null()).then(|| {
            // SAFETY: A non-null `english` and its `english_displayed` are NUL-terminated
            // strings owned by the node.
            unsafe {
                (
                    CStr::from_ptr(self.english.cast()).to_bytes(),
                    CStr::from_ptr(self.english_displayed.cast()).to_bytes(),
                )
            }
        })
    }
    fn has_name(&self, part: &[u8]) -> bool {
        let displayed = self.displayed_cstr().map_or(&[][..], CStr::to_bytes);
        super::menu_name_equal_bytes(part, self.name_bytes(), displayed, self.english_bytes())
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
        let len = match rest {
            [a, b, ..] if *a < 0x80 && *b < 0x80 => 1,
            _ => crate::grapheme::cluster_len_slice::<false>(rest, arabic, |a, b, state| {
                crate::utf8proc::grapheme_break_stateful(a, b, Some(state))
            })
            .clamp(1, rest.len()),
        };
        part.extend_from_slice(&rest[..len]);
        at += len;
    }
    (part, at)
}
impl<'a> Siblings<'a> {
    /// `first` and the menus after it in its sibling list.
    pub(crate) fn from_first(first: Option<&'a Menu>) -> Self {
        Self {
            next: first.map_or(ptr::null_mut(), |menu| ptr::from_ref(menu).cast_mut()),
            _tree: core::marker::PhantomData,
        }
    }
}
/// Runs `f` on the top-level menus. `f` must not change the menu tree.
pub(crate) fn with_root_menus<R>(f: impl FnOnce(Siblings<'_>) -> R) -> R {
    // SAFETY: `root_menu` is the main-thread head link of the menu tree.
    let head = unsafe {
        *crate::startup::globals_retired::root_menu
            .get()
            .cast_const()
            .cast::<*mut Menu>()
    };
    f(Siblings {
        next: head,
        _tree: core::marker::PhantomData,
    })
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

pub(crate) fn reovim_menu_text(
    input: &[u8],
    mnemonic: Option<&mut i32>,
    accelerator: Option<&mut *mut u8>,
) -> *mut u8 {
    let (displayed, parsed_mnemonic, parsed_accel) = parse_menu_text_bytes(input);
    if let (Some(accel), Some(slot)) = (parsed_accel, accelerator) {
        *slot = crate::value::duplicate_bytes(accel);
    }
    if let (Some(m), Some(slot)) = (parsed_mnemonic, mnemonic) {
        *slot = m;
    }
    crate::value::duplicate_bytes(&displayed)
}

pub(crate) fn reovim_menutrans_lookup(name: &[u8]) -> *mut u8 {
    if let Some(to) = translation::lookup_translation_from(name) {
        return to.cast_mut();
    }
    let (displayed, _, _) = parse_menu_text_bytes(name);
    translation::lookup_translation_without_ampersand(&displayed)
        .map_or(ptr::null_mut(), |p| p.cast_mut())
}

pub(crate) fn reovim_free_menu_string(menu: &mut Menu, index: usize) {
    let target = menu.strings[index];
    let count = menu.strings.iter().filter(|&&p| p == target).count();
    if count == 1 {
        // SAFETY: `target` is owned uniquely by `menu.strings[index]` and allocated with `xmalloc`/`xstrdup`.
        unsafe { reovim_base::allocation::ops::free(target.cast()) };
    }
    menu.strings[index] = ptr::null_mut();
}

pub(crate) fn reovim_free_menu(link: &mut *mut Menu) {
    let menu_ptr = *link;
    if menu_ptr.is_null() {
        return;
    }
    // SAFETY: `link` points to a live owned `Menu` node allocated via `xcalloc`.
    unsafe {
        let menu = &mut *menu_ptr;
        *link = menu.next;
        for text in [
            menu.name,
            menu.displayed,
            menu.english,
            menu.english_displayed,
            menu.accelerator,
        ] {
            reovim_base::allocation::ops::free(text.cast());
        }
        for i in 0..8 {
            reovim_free_menu_string(menu, i);
        }
        reovim_base::allocation::ops::free(menu_ptr.cast());
    }
}

#[cfg(test)]
mod ownership_safe_tests {
    use super::{build_popup_mode_name, parse_menu_text_bytes};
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
