//! The mappings and abbreviations: one table for all buffers, and one for each buffer that has some
//! of its own.
//!
//! No borrow of a table leaves this module. A mapping is handed out as an [`Rc`], which stays valid
//! when the code that a mapping runs removes it.
use super::{MODE_MAP_ALL, MODE_TERMINAL};
use crate::script::LuaCallback;
use crate::value::expression::evaluator::parser::ScriptContext;
use core::cell::{Cell, RefCell};
use core::mem::{self, ManuallyDrop};
use core::ops::{ControlFlow, Range};
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
use reovim_base::typed_refs::{LiveBuffer, buf};
use std::ffi::CString;
use std::rc::{Rc, Weak};

/// What a mapping does.
pub(crate) struct Action {
    /// The right side as it is typed, or the expression of an `<expr>` mapping.
    pub(crate) text: CString,
    /// The right side as the user wrote it.
    pub(super) original: CString,
    pub(super) callback: Option<LuaCallback>,
    pub(super) description: Option<CString>,
    /// The `noremap` argument for the typeahead.
    pub(crate) noremap: i32,
    pub(crate) silent: bool,
    pub(crate) nowait: bool,
    pub(crate) expression: bool,
    pub(super) replace_keycodes: bool,
    pub(super) script: ScriptContext,
}

pub(crate) struct Mapping {
    pub(super) keys: CString,
    /// Shared by the two spellings of the same keys.
    pub(crate) action: Rc<Action>,
    /// The spelling with a simplified key, like <C-I> as <Tab>.
    pub(super) simplified: bool,
    mode: Cell<i32>,
    /// The other spelling, while it is in the table too.
    alternate: RefCell<Weak<Mapping>>,
}

impl Mapping {
    pub(super) fn new(keys: CString, action: Rc<Action>, mode: i32, simplified: bool) -> Self {
        Self {
            keys,
            action,
            simplified,
            mode: Cell::new(mode),
            alternate: RefCell::default(),
        }
    }

    pub(crate) fn keys(&self) -> &[u8] {
        self.keys.as_bytes()
    }

    pub(crate) fn mode(&self) -> i32 {
        self.mode.get()
    }

    pub(super) fn set_mode(&self, mode: i32) {
        self.mode.set(mode);
    }

    pub(crate) fn alternate(&self) -> Option<Rc<Mapping>> {
        self.alternate.borrow().upgrade()
    }

    /// Makes `first` and `second` the two spellings of one mapping.
    pub(super) fn pair(first: &Rc<Self>, second: &Rc<Self>) {
        first.alternate.replace(Rc::downgrade(second));
        second.alternate.replace(Rc::downgrade(first));
    }

    /// The mapping leaves the table.
    fn unpair(&self) {
        if let Some(other) = self.alternate.take().upgrade() {
            other.alternate.take();
        }
    }
}

/// Whose mappings: those of all buffers or those of one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Global,
    Buffer(i32),
}

impl Place {
    pub(super) fn of(buffer: LiveBuffer<'_>) -> Self {
        Self::Buffer(buffer.read(buf::NUMBER))
    }

    /// The mappings of `buffer`, or the global ones without a buffer.
    pub(super) fn of_opt(buffer: Option<LiveBuffer<'_>>) -> Self {
        buffer.map_or(Self::Global, Self::of)
    }

    pub(super) fn current() -> Self {
        Self::of_opt(crate::value::window::host::curbuf_live())
    }
}

const LISTS: usize = 256;

/// The list that a mapping of the modes `mode` whose keys start with `first` is in.
pub(super) fn list_of(mode: i32, first: i32) -> usize {
    if mode & (MODE_MAP_ALL | MODE_TERMINAL) != 0 {
        first as usize
    } else {
        (first ^ 0x80) as usize
    }
}

/// All the lists that there are for mappings or for abbreviations.
pub(super) fn all_lists(abbreviation: bool) -> Range<usize> {
    0..if abbreviation { 1 } else { LISTS }
}

/// Lists of mappings, each with the newest one last: it is looked at first.
struct Table {
    mappings: [Vec<Rc<Mapping>>; LISTS],
    abbreviations: Vec<Rc<Mapping>>,
}

impl Table {
    const fn new() -> Self {
        Self {
            mappings: [const { Vec::new() }; LISTS],
            abbreviations: Vec::new(),
        }
    }

    fn list(&self, abbreviation: bool, index: usize) -> &[Rc<Mapping>] {
        if abbreviation {
            &self.abbreviations
        } else {
            self.mappings.get(index).map_or(&[], Vec::as_slice)
        }
    }

    fn list_mut(&mut self, abbreviation: bool, index: usize) -> &mut Vec<Rc<Mapping>> {
        if abbreviation {
            &mut self.abbreviations
        } else {
            &mut self.mappings[index]
        }
    }

    /// Adds a mapping, before all others of its list.
    fn push(&mut self, abbreviation: bool, index: usize, mapping: Rc<Mapping>) {
        if !abbreviation {
            USED[index / 64].fetch_or(1 << (index % 64), Relaxed);
        }
        self.list_mut(abbreviation, index).push(mapping);
    }
}

/// A bit for each list that can have a mapping, in any table. It is read for each key, and most keys
/// start no mapping. A list that is empty again keeps its bit.
static USED: [AtomicU64; LISTS / 64] = [const { AtomicU64::new(0) }; LISTS / 64];

/// Whether a mapping of the modes `mode` can start with `first`.
#[inline]
pub(crate) fn may_start(mode: i32, first: i32) -> bool {
    let index = list_of(mode, first);
    USED.get(index / 64)
        .is_some_and(|bits| bits.load(Relaxed) >> (index % 64) & 1 != 0)
}

struct Tables {
    global: Table,
    /// By buffer number.
    buffers: Vec<Option<Box<Table>>>,
}

impl Tables {
    fn get(&self, place: Place) -> Option<&Table> {
        match place {
            Place::Global => Some(&self.global),
            Place::Buffer(number) => self.buffers.get(usize::try_from(number).ok()?)?.as_deref(),
        }
    }

    /// The table of the current buffer.
    #[inline]
    fn current(&self) -> Option<&Table> {
        // Most of the time no buffer has one, and this is asked for each key.
        if self.buffers.is_empty() {
            return None;
        }
        self.get(Place::current())
    }

    fn get_mut(&mut self, place: Place) -> Option<&mut Table> {
        match place {
            Place::Global => Some(&mut self.global),
            Place::Buffer(number) => self
                .buffers
                .get_mut(usize::try_from(number).ok()?)?
                .as_deref_mut(),
        }
    }

    fn get_or_make(&mut self, place: Place) -> &mut Table {
        match place {
            Place::Global => &mut self.global,
            Place::Buffer(number) => {
                let at = usize::try_from(number).expect("a buffer has a positive number");
                if at >= self.buffers.len() {
                    self.buffers.resize_with(at + 1, || None);
                }
                self.buffers[at].get_or_insert_with(|| Box::new(Table::new()))
            }
        }
    }
}

std::thread_local! {
    // Not dropped at exit: Lua, which has the callbacks, is closed before.
    static TABLES: ManuallyDrop<RefCell<Tables>> = const {
        ManuallyDrop::new(RefCell::new(Tables { global: Table::new(), buffers: Vec::new() }))
    };
}

/// What becomes of a mapping that [`change`] visits.
pub(super) enum Change {
    Keep,
    /// Its modes are others now. Without a mode it goes.
    Modes,
    Replace(Rc<Mapping>),
    /// The visit ends here.
    Stop,
}

/// Shows `visit` the mappings of a list, the newest first, and changes them as it says. It must not
/// use the tables.
pub(super) fn change(
    place: Place,
    abbreviation: bool,
    index: usize,
    mut visit: impl FnMut(&Mapping) -> Change,
) {
    // Dropped after the borrow: releasing a Lua function may run Lua code.
    let mut gone = Vec::new();
    TABLES.with(|tables| {
        let mut tables = tables.borrow_mut();
        let Some(table) = tables.get_mut(place) else {
            return;
        };
        let mut at = table.list(abbreviation, index).len();
        while at > 0 {
            at -= 1;
            let list = table.list_mut(abbreviation, index);
            match visit(&list[at]) {
                Change::Keep => {}
                Change::Stop => return,
                Change::Replace(new) => gone.push(mem::replace(&mut list[at], new)),
                Change::Modes => {
                    let mode = list[at].mode();
                    let first = list[at].keys().first().copied().unwrap_or(0);
                    let target = list_of(mode, i32::from(first));
                    if mode == 0 {
                        gone.push(list.remove(at));
                    } else if !abbreviation && target != index {
                        let mapping = list.remove(at);
                        table.push(false, target, mapping);
                    }
                }
            }
        }
    });
    for mapping in gone {
        mapping.unpair();
    }
}

/// Adds a mapping, before all others of its list.
pub(super) fn add(place: Place, abbreviation: bool, mapping: &Rc<Mapping>) {
    let first = mapping.keys().first().copied().unwrap_or(0);
    let index = list_of(mapping.mode(), i32::from(first));
    TABLES.with(|tables| {
        tables
            .borrow_mut()
            .get_or_make(place)
            .push(abbreviation, index, Rc::clone(mapping));
    });
}

/// Drops the table of a buffer that has no mapping any more.
pub(super) fn trim(place: Place) {
    let Place::Buffer(number) = place else { return };
    TABLES.with(|tables| {
        let mut tables = tables.borrow_mut();
        let slot = usize::try_from(number)
            .ok()
            .and_then(|at| tables.buffers.get_mut(at));
        if let Some(slot) = slot
            && slot.as_ref().is_some_and(|table| {
                table.abbreviations.is_empty() && table.mappings.iter().all(Vec::is_empty)
            })
        {
            *slot = None;
        }
    });
}

/// The first mapping in `lists` that `pick` takes. `pick` must not change a mapping.
pub(super) fn find(
    place: Place,
    abbreviation: bool,
    lists: Range<usize>,
    mut pick: impl FnMut(&Mapping) -> bool,
) -> Option<Rc<Mapping>> {
    TABLES.with(|tables| {
        let tables = tables.borrow();
        let table = tables.get(place)?;
        lists
            .flat_map(|index| table.list(abbreviation, index).iter().rev())
            .find(|mapping| pick(mapping))
            .cloned()
    })
}

/// The mappings in `lists` that `pick` takes, in the order in which they are listed. `pick` must not
/// change a mapping.
pub(super) fn matching(
    place: Place,
    abbreviation: bool,
    lists: Range<usize>,
    mut pick: impl FnMut(&Mapping) -> bool,
) -> Vec<Rc<Mapping>> {
    TABLES.with(|tables| {
        let tables = tables.borrow();
        let table = tables.get(place);
        lists
            .flat_map(|index| {
                table
                    .map_or(&[][..], |table| table.list(abbreviation, index))
                    .iter()
                    .rev()
            })
            .filter(|mapping| pick(mapping))
            .cloned()
            .collect()
    })
}

/// Shows `visit` the mappings whose keys can start with `first`: the ones of the current buffer, then
/// the global ones, until it breaks. `visit` must not change a mapping.
pub(crate) fn visit_candidates(
    mode: i32,
    first: i32,
    mut visit: impl FnMut(&Rc<Mapping>) -> ControlFlow<()>,
) {
    let index = list_of(mode, first);
    TABLES.with(|tables| {
        let tables = tables.borrow();
        for table in [tables.current(), Some(&tables.global)]
            .into_iter()
            .flatten()
        {
            for mapping in table.list(false, index).iter().rev() {
                if visit(mapping).is_break() {
                    return;
                }
            }
        }
    });
}

/// What the first abbreviation that `pick` takes does: one of the current buffer, else a global
/// one. `pick` must not change a mapping.
pub(super) fn find_abbreviation(mut pick: impl FnMut(&Mapping) -> bool) -> Option<Rc<Action>> {
    TABLES.with(|tables| {
        let tables = tables.borrow();
        for table in [tables.current(), Some(&tables.global)]
            .into_iter()
            .flatten()
        {
            for mapping in table.abbreviations.iter().rev() {
                if pick(mapping) {
                    return Some(Rc::clone(&mapping.action));
                }
            }
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mapping(keys: &[u8], mode: i32) -> Rc<Mapping> {
        let text = || CString::new("x").unwrap();
        let action = Action {
            text: text(),
            original: text(),
            callback: None,
            description: None,
            noremap: 0,
            silent: false,
            nowait: false,
            expression: false,
            replace_keycodes: false,
            script: ScriptContext {
                id: 0,
                sequence: 0,
                line: 0,
                channel: 0,
            },
        };
        let keys = CString::new(keys).unwrap();
        Rc::new(Mapping::new(keys, Rc::new(action), mode, false))
    }

    #[test]
    fn a_list_with_a_mapping_is_marked() {
        let n = mapping(b"\x07x", 1);
        add(Place::Global, false, &n);
        assert!(may_start(1, 7));
        assert!(!may_start(1, 300) && !may_start(1, -1));
        // It moves to the list of the modes that it has now.
        let mixed = mapping(b"\x06x", 1 | 8);
        add(Place::Global, false, &mixed);
        change(Place::Global, false, list_of(1, 6), |mapping| {
            mapping.set_mode(8);
            Change::Modes
        });
        assert!(may_start(8, 6));
    }

    #[test]
    fn a_mapping_that_loses_modes_changes_its_list_and_then_goes() {
        let place = Place::Buffer(3);
        let (first, second) = (mapping(b"a", 1 | 16), mapping(b"a", 1));
        add(place, false, &first);
        add(place, false, &second);
        Mapping::pair(&first, &second);
        let drop_mode = |mode: i32, index: usize| {
            change(place, false, index, |mapping| {
                mapping.set_mode(mapping.mode() & !mode);
                Change::Modes
            });
        };
        drop_mode(1, usize::from(b'a'));
        assert!(first.alternate().is_none());
        let left = |mode| matching(place, false, all_lists(false), |m| m.mode() & mode != 0).len();
        assert_eq!((left(1), left(16)), (0, 1));
        drop_mode(16, usize::from(b'a' ^ 0x80));
        trim(place);
        assert_eq!(left(-1), 0);
        TABLES.with(|tables| assert!(tables.borrow().get(place).is_none()));
    }
}
