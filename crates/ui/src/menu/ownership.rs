//! Menu string allocation, translations and alias-aware destruction.
use super::{retired, translation};
use crate::allocation::reovim_xmemdupz;
use crate::options::bytes;
use core::ptr;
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
        }
    }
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
impl Menu {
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
        unsafe { core::ffi::CStr::from_ptr(self.name.cast()) }.to_bytes()
    }
    /// The displayed text, when the node has one.
    pub(crate) fn displayed_cstr(&self) -> Option<&core::ffi::CStr> {
        // SAFETY: A non-null `displayed` is a NUL-terminated string owned by the node.
        (!self.displayed.is_null())
            .then(|| unsafe { core::ffi::CStr::from_ptr(self.displayed.cast()) })
    }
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
unsafe fn cluster_length(p: *const u8) -> i32 {
    unsafe {
        if *p == 0 {
            0
        } else if *p < 0x80 && *p.add(1) < 0x80 {
            1
        } else {
            retired::utfc_ptr2len(p)
        }
    }
}
unsafe fn shift_left(p: *mut u8) {
    unsafe { ptr::copy(p.add(1), p, bytes(p.add(1)).len() + 1) }
}
/// # Safety
/// Mutable Native name and Unicode cluster service obey menu_name_skip's contract.
pub(crate) unsafe fn reovim_menu_name_skip(name: *mut u8) -> *mut u8 {
    unsafe {
        let mut p = name;
        while *p != 0 && *p != b'.' {
            if matches!(*p, b'\\' | 22) {
                shift_left(p);
                if *p == 0 {
                    break;
                }
            }
            p = p.add(cluster_length(p) as usize);
        }
        if *p != 0 {
            *p = 0;
            p = p.add(1);
        }
        p
    }
}
/// # Safety
/// Mutable Native translation name and cluster service obey the original contract.
pub(crate) unsafe fn reovim_menu_unescape_name(name: *mut u8) {
    unsafe {
        let mut p = name;
        while *p != 0 && *p != b'.' {
            if *p == b'\\' {
                shift_left(p);
            }
            p = p.add(cluster_length(p) as usize);
        }
    }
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

fn alloc_nul_bytes(src: &[u8]) -> *mut u8 {
    // SAFETY: `src` is a valid byte slice; `reovim_xmemdupz` allocates a NUL-terminated copy.
    unsafe { reovim_xmemdupz(src.as_ptr().cast(), src.len()).cast::<u8>() }
}

pub(crate) fn reovim_menu_text(
    input: &[u8],
    mnemonic: Option<&mut i32>,
    accelerator: Option<&mut *mut u8>,
) -> *mut u8 {
    let (displayed, parsed_mnemonic, parsed_accel) = parse_menu_text_bytes(input);
    if let (Some(accel), Some(slot)) = (parsed_accel, accelerator) {
        *slot = alloc_nul_bytes(accel);
    }
    if let (Some(m), Some(slot)) = (parsed_mnemonic, mnemonic) {
        *slot = m;
    }
    alloc_nul_bytes(&displayed)
}

pub(crate) fn reovim_popup_mode_name(name: &[u8], index: usize) -> *mut u8 {
    debug_assert!(name.len() >= 4);
    let mode_bytes = retired::MENU_MODE_NAMES[index];
    let built = build_popup_mode_name(name, mode_bytes);
    alloc_nul_bytes(&built)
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
