//! The loaded spell files (nvim's `first_lang` list): one arena owns them until `take_all`.
//!
//! A [`SpellFile`] is safe to keep across autocommands, which can free every spell file with
//! `:set encoding`. Using one after that is reported as an internal error (`E685`) and reads nothing.
use crate::{
    spell_dictionary::clear,
    spell_file_read,
    spell_lookup::cstr_prefix_eq,
    spell_models::{Language, Slang},
};
use core::ffi::CStr;
use reovim_base::arena::{SlotArena, SlotId, stale_message};
use std::cell::RefCell;
use std::rc::Rc;

#[cfg(not(test))]
use reovim_base::upcalls::siemsg;
#[cfg(test)]
use tests::siemsg;

struct SpellFileTag;

/// Names a loaded spell file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SpellFile(SlotId<SpellFileTag>);

pub(crate) struct Store {
    arena: SlotArena<SpellFileTag, Rc<Slang>>,
    /// In the order of loading.
    files: Vec<SpellFile>,
}

impl Store {
    pub(crate) fn get(&self, file: SpellFile) -> Option<&Slang> {
        self.arena.get(file.0).map(Rc::as_ref)
    }

    pub(crate) fn get_rc(&self, file: SpellFile) -> Option<Rc<Slang>> {
        self.arena.get(file.0).cloned()
    }

    fn last_of(&self, files: &[SpellFile], wanted: impl Fn(&Slang) -> bool) -> Option<SpellFile> {
        let is_wanted = |file: &SpellFile| self.get(*file).is_some_and(&wanted);
        files.iter().rev().copied().find(is_wanted)
    }

    /// `file` when it has the wanted items, else the first of `files` for the same language that has
    /// them; `None` when there is none.
    fn with_items(
        &self,
        file: SpellFile,
        files: &[(SpellFile, i32)],
        has_items: impl Fn(&Slang) -> bool,
    ) -> Option<SpellFile> {
        let same_language = |other: &Slang| {
            let slang = self.get(file);
            slang.is_some_and(|slang| cstr_prefix_eq(slang.name_bytes(), other.name_bytes(), 2))
        };
        if self.get(file).is_some_and(&has_items) {
            Some(file)
        } else {
            let wanted = |slang: &Slang| has_items(slang) && same_language(slang);
            let mut others = files.iter().map(|&(other, _)| other);
            others.find(|&other| self.get(other).is_some_and(wanted))
        }
    }
}

std::thread_local! {
    static STORE: RefCell<Store> = const {
        RefCell::new(Store { arena: SlotArena::new(), files: Vec::new() })
    };
}

/// Calls `read` with a shared borrow of the loaded spell file store. `read` must not load or free
/// spell files.
pub(crate) fn with_store<R>(read: impl FnOnce(&Store) -> R) -> R {
    STORE.with_borrow(read)
}

/// Takes all spell files out; every [`SpellFile`] is stale from here on. The caller has cleared the
/// [`Language`] entries that point at them.
pub(crate) fn take_all() -> impl Iterator<Item = Rc<Slang>> {
    let removed: Vec<_> = STORE.with_borrow_mut(|store| {
        let files = core::mem::take(&mut store.files);
        let remove = |file: SpellFile| store.arena.remove(file.0);
        files.into_iter().filter_map(remove).collect()
    });
    removed.into_iter()
}

impl SpellFile {
    fn insert(slang: Box<Slang>) -> Self {
        STORE.with_borrow_mut(|store| {
            let file = Self(store.arena.insert(Rc::new(*slang)));
            store.files.push(file);
            file
        })
    }

    /// The last loaded file that is `wanted`.
    pub(crate) fn find(wanted: impl Fn(&Slang) -> bool) -> Option<Self> {
        STORE.with_borrow(|store| store.last_of(&store.files, wanted))
    }

    /// The last file that is `wanted` of the ones loaded before this one.
    pub(crate) fn find_older(self, wanted: impl Fn(&Slang) -> bool) -> Option<Self> {
        STORE.with_borrow(|store| {
            let index = store.files.iter().rposition(|&file| file == self)?;
            store.last_of(&store.files[..index], wanted)
        })
    }

    /// Reads the spell file `path` as language `name` and adds it to the loaded ones.
    pub(crate) fn load(path: &CStr, name: &CStr, silent: bool) -> Option<Self> {
        spell_file_read::read(path, Some(name), silent).map(Self::insert)
    }

    /// Returns `true` until the spell files are freed.
    pub(crate) fn is_live(self) -> bool {
        STORE.with_borrow(|store| store.arena.contains(self.0))
    }

    /// Returns a reference-counted snapshot of the spell file, `None` when it was freed.
    /// Does not report a stale error when a script freed spell files meanwhile.
    pub(crate) fn snapshot(self) -> Option<Rc<Slang>> {
        STORE.with_borrow(|store| store.get_rc(self))
    }

    /// Calls `read` with the spell file; `None` when it was freed (without reporting `E685`).
    pub(crate) fn try_read<R>(self, read: impl FnOnce(&Slang) -> R) -> Option<R> {
        STORE.with_borrow(|store| store.get(self).map(read))
    }

    /// Calls `read` with the spell file; `None` when it was freed. `read` cannot load or free files.
    #[track_caller]
    pub(crate) fn read<R>(self, read: impl FnOnce(&Slang) -> R) -> Option<R> {
        let result = STORE.with_borrow(|store| store.get(self).map(read));
        if result.is_none() {
            report_stale("spell file read", self);
        }
        result
    }

    /// Calls `change` with the spell file; does nothing when it was freed.
    #[track_caller]
    pub(crate) fn change<R>(self, change: impl FnOnce(&mut Slang) -> R) -> Option<R> {
        let (live, result) = STORE.with_borrow_mut(|store| {
            let Some(slot) = store.arena.get_mut(self.0) else {
                return (false, None);
            };
            (true, Rc::get_mut(slot).map(change))
        });
        if !live {
            report_stale("spell file changed", self);
        }
        result
    }

    /// Takes the spell file out for an out-of-borrow rebuild (`reload`, `:mkspell`), leaving an
    /// empty placeholder in its slot meanwhile.
    pub(crate) fn take_for_edit(self) -> Option<Box<Slang>> {
        let old = STORE.with_borrow_mut(|store| {
            let slot = store.arena.get_mut(self.0)?;
            Some(core::mem::replace(slot, Rc::new(Slang::new())))
        });
        let Some(old) = old else {
            report_stale("spell file changed", self);
            return None;
        };
        match Rc::try_unwrap(old) {
            Ok(slang) => Some(Box::new(slang)),
            Err(shared) => {
                // Another snapshot still holds the old dictionaries; start a fresh Slang keeping
                // the identity metadata that `clear` preserves.
                let mut fresh = Box::new(Slang::new());
                fresh.sl_name = shared.sl_name.clone();
                fresh.sl_fname = shared.sl_fname.clone();
                fresh.sl_add = shared.sl_add;
                fresh.sl_nobreak = shared.sl_nobreak;
                Some(fresh)
            }
        }
    }

    /// Places a rebuilt spell file back into its slot (if it was not freed meanwhile).
    pub(crate) fn put_back(self, slang: Box<Slang>) {
        let replaced = STORE.with_borrow_mut(|store| {
            let slot = store.arena.get_mut(self.0)?;
            *slot = Rc::new(*slang);
            Some(())
        });
        if replaced.is_none() {
            report_stale("spell file changed", self);
        }
    }

    /// Reads the words of the file again from `path`; leaves it empty when that fails.
    #[track_caller]
    pub(crate) fn reload(self, path: &CStr) {
        // Reading gives messages. The store is not borrowed then, and has an empty file meanwhile.
        let Some(mut slang) = self.take_for_edit() else {
            return;
        };
        clear(&mut slang);
        if !spell_file_read::read_into(path, &mut slang, false) {
            clear(&mut slang);
        }
        self.put_back(slang);
    }
}

/// The entries of `files` and their regions for the language list of a window. `free_all` clears those
/// lists before it frees the files.
#[track_caller]
pub(crate) fn entries(files: &[(SpellFile, i32)]) -> Vec<Language> {
    let entries: Vec<_> = STORE.with_borrow(|store| {
        let entry = |&(file, region): &(SpellFile, i32)| {
            store.arena.get(file.0)?;
            Some(Language {
                lp_slang: file,
                lp_sallang: store.with_items(file, files, |slang| slang.sl_sal.has_rules()),
                lp_replang: store.with_items(file, files, |slang| !slang.sl_rep.is_empty()),
                lp_region: region,
            })
        };
        files.iter().filter_map(entry).collect()
    });
    if entries.len() < files.len()
        && let Some(&(stale, _)) = files.iter().find(|(file, _)| !file.is_live())
    {
        report_stale("spell file used", stale);
    }
    entries
}

#[cold]
#[track_caller]
fn report_stale(action: &str, file: SpellFile) {
    if let Some(message) = stale_message(action, file.0) {
        siemsg(message.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spell_models::RepEntry;

    std::thread_local! {
        static ERRORS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    /// Stands in for the editor's message code, which this crate's tests do not link.
    pub(super) fn siemsg(text: &[u8]) {
        ERRORS.with_borrow_mut(|errors| errors.push(String::from_utf8_lossy(text).into_owned()));
    }

    fn insert(name: &[u8]) -> SpellFile {
        let mut slang = Box::new(Slang::new());
        slang.set_name_bytes(name);
        SpellFile::insert(slang)
    }

    fn name(file: SpellFile) -> Option<Vec<u8>> {
        file.read(|slang| slang.name_bytes().to_vec())
    }

    #[test]
    fn files_are_listed_last_loaded_first() {
        for round in [[&b"en"[..], b"de", b"nl"], [b"fr", b"it", b"es"]] {
            for language in round {
                insert(language);
            }
            let first = SpellFile::find(|_| true);
            let files = core::iter::successors(first, |file| file.find_older(|_| true));
            let names: Vec<_> = files.filter_map(name).collect();
            assert_eq!(names, [round[2], round[1], round[0]]);
            let middle = SpellFile::find(|slang| slang.name_bytes() == round[1]);
            assert_eq!(middle.and_then(name).as_deref(), Some(round[1]));
            assert_eq!(take_all().count(), 3);
            assert!(SpellFile::find(|_| true).is_none());
        }
    }

    #[test]
    fn entries_take_missing_items_from_a_file_of_the_same_language() {
        let files = [
            insert(b"en"),
            insert(b"de"),
            insert(b"en_add"),
            insert(b"en"),
        ];
        let rep = RepEntry {
            from: vec![b'f'],
            to: vec![b'p', b'h'],
        };
        for file in &files[1..] {
            file.change(|slang| slang.sl_rep.push(rep.clone()));
        }
        let entries = entries(&files.map(|file| (file, 255)));
        let rep_of = |index: usize| {
            let rep = entries[index].lp_replang?;
            entries.iter().position(|entry| entry.lp_slang == rep)
        };
        assert_eq!(
            [0, 1, 2, 3].map(rep_of),
            [Some(2), Some(1), Some(2), Some(3)]
        );
        assert!(entries.iter().all(|entry| entry.lp_sallang.is_none()));
        assert_eq!(take_all().count(), 4);
    }

    #[test]
    fn a_stale_handle_is_an_internal_error_and_reads_nothing() {
        let (en, de) = (insert(b"en"), insert(b"de"));
        assert_eq!(entries(&[(en, 255), (de, 1)]).len(), 2);
        assert_eq!(take_all().count(), 2);
        let new = insert(b"nl");
        assert!(!en.is_live() && !de.is_live() && new.is_live());
        assert_eq!(ERRORS.take(), [""; 0]);

        for _ in 0..3 {
            assert_eq!(name(en), None);
        }
        assert_eq!(de.change(|slang| slang.sl_nobreak = true), None);
        let entries = entries(&[(de, 255), (new, 1), (en, 255)]);
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.lp_region)
                .collect::<Vec<_>>(),
            [1]
        );
        assert_eq!(name(new).as_deref(), Some(&b"nl"[..]));
        assert_eq!(new.read(|slang| slang.sl_nobreak), Some(false));

        let errors = ERRORS.take();
        let expected = ["read", "changed", "used"];
        assert_eq!(errors.len(), expected.len(), "{errors:?}");
        for (error, action) in errors.iter().zip(expected) {
            let start = format!("E685: Internal error: spell file {action} after it was freed, ");
            assert!(error.starts_with(&start), "{error}");
        }
        assert_eq!(take_all().count(), 1);
    }
}
