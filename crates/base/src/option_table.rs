//! A row of the option table: what the editor knows about one option.
//!
//! Everything a row says about an option is fixed at compile time, except its flags, its default
//! value and the place where it was last set, which are cells of their own.
use crate::editor_globals::OptionFlags;
use crate::expand::Expand;
use crate::found_names::{FoundNames, NameMatches};
use crate::option_slot::OptionSlot;
use crate::option_text::{OptionText, StringOption};
use crate::option_values::{BoolOption, NumberOption};
use crate::options_consts::{OptionContext, OptionData, OptionSet, OptionString, OptionValue};
use core::ffi::CStr;
use core::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering::Relaxed};

/// Called after the option was set; returns an error message or null.
pub type DidSetOption = unsafe extern "C" fn(&mut OptionSet<'_>) -> *const u8;
/// Lists the values that complete the option; `None` when nothing can be completed.
pub type ExpandOption = fn(&mut OptionExpand<'_>) -> Option<FoundNames>;

/// The option value that is completed.
pub struct OptionExpand<'a> {
    pub index: i32,
    /// The value the option has, escaped as for a command line.
    pub value: &'a [u8],
    pub append: bool,
    pub include_original: bool,
    pub matches: &'a mut NameMatches<'a>,
    pub context: &'a Expand,
    /// The value on the command line, with the text after the cursor.
    pub set_argument: &'a [u8],
}

/// The type of an option's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum OptionKind {
    Boolean = 0,
    Number = 1,
    String = 2,
}

impl OptionKind {
    /// The number `OptionValue::kind` has for a value of this type.
    pub const fn code(self) -> i32 {
        self as i32
    }
}

/// The place an option can have a value of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionScope {
    Global = 0,
    Window = 1,
    Buffer = 2,
}

/// Where the global value of an option is stored.
pub enum OptionVariable {
    /// A window option: it has no global variable.
    None,
    Boolean(&'static BoolOption),
    Number(&'static NumberOption),
    Text(&'static StringOption),
    /// A hidden option: its default value is all there is.
    Default,
}

impl BoolOption {
    pub const fn variable(&'static self) -> OptionVariable {
        OptionVariable::Boolean(self)
    }
}
impl NumberOption {
    pub const fn variable(&'static self) -> OptionVariable {
        OptionVariable::Number(self)
    }
}
impl StringOption {
    pub const fn variable(&'static self) -> OptionVariable {
        OptionVariable::Text(self)
    }
}
/// The default of an option, of the kind its row was made with. For a hidden option it is the
/// value as well.
pub enum OptionDefault {
    Boolean(BoolOption),
    Number(NumberOption),
    Text {
        built_in: &'static CStr,
        /// What counts instead of `built_in` once it was given a value.
        own: StringOption,
    },
}

impl OptionDefault {
    pub const fn boolean(value: i32) -> Self {
        Self::Boolean(BoolOption::with_value(value))
    }
    pub const fn number(value: i64) -> Self {
        Self::Number(NumberOption::with_value(value))
    }
    pub const fn text(value: &'static CStr) -> Self {
        Self::Text {
            built_in: value,
            own: StringOption::new(),
        }
    }

    pub fn get(&self) -> OptionValue {
        match self {
            Self::Boolean(value) => OptionValue {
                kind: OptionKind::Boolean.code(),
                data: OptionData {
                    boolean: value.tri_state(),
                },
            },
            Self::Number(value) => OptionValue {
                kind: OptionKind::Number.code(),
                data: OptionData {
                    number: value.get(),
                },
            },
            Self::Text { own, .. } if own.is_initialized() => text_value(&own.read()),
            Self::Text { built_in, .. } => text_value(built_in),
        }
    }

    /// Gives `read` the default text; `None` for an option that has no text.
    pub fn read_text<R>(&self, read: impl FnOnce(&CStr) -> R) -> Option<R> {
        match self {
            Self::Boolean(_) | Self::Number(_) => None,
            Self::Text { own, .. } if own.is_initialized() => Some(read(&own.read())),
            Self::Text { built_in, .. } => Some(read(built_in)),
        }
    }

    pub const fn kind(&self) -> OptionKind {
        match self {
            Self::Boolean(_) => OptionKind::Boolean,
            Self::Number(_) => OptionKind::Number,
            Self::Text { .. } => OptionKind::String,
        }
    }

    /// Stores a new default and frees the text it replaces. A value of another type is refused
    /// and `false` is returned.
    pub fn set(&self, value: DefaultValue) -> bool {
        match (self, value) {
            (Self::Boolean(slot), DefaultValue::Boolean(value)) => slot.set_tri_state(value),
            (Self::Number(slot), DefaultValue::Number(value)) => slot.set(value),
            (Self::Text { own, .. }, DefaultValue::Text(text)) => drop(own.replace(text)),
            _ => return false,
        }
        true
    }

    /// Copies a built-in text to the heap. `:set` replaces the default of a hidden option like the
    /// value of any other option, so that has to be a text of its own.
    pub fn make_own(&self) {
        if let Self::Text { built_in, own } = self
            && !own.is_initialized()
        {
            own.set(built_in.to_bytes());
        }
    }

    /// The default as the value of a hidden option, which has no other.
    pub(crate) const fn slot(&self) -> OptionSlot<'_> {
        match self {
            Self::Boolean(value) => OptionSlot::Boolean(value),
            Self::Number(value) => OptionSlot::Number(value),
            Self::Text { own, .. } => OptionSlot::Text(own),
        }
    }
}

/// `text` as an option value. The value borrows: it does not keep the text alive.
fn text_value(text: &CStr) -> OptionValue {
    OptionValue {
        kind: OptionKind::String.code(),
        data: OptionData {
            string: OptionString {
                data: text.as_ptr().cast_mut().cast(),
                size: text.count_bytes(),
            },
        },
    }
}

/// A value for `OptionDefault::set`.
pub enum DefaultValue {
    Boolean(i32),
    Number(i64),
    Text(OptionText),
}

/// The script position that last set the option.
#[derive(Default)]
pub struct ContextCell {
    id: AtomicI32,
    sequence: AtomicI32,
    line: AtomicI32,
    channel: AtomicU64,
}

impl ContextCell {
    pub const fn new() -> Self {
        Self {
            id: AtomicI32::new(0),
            sequence: AtomicI32::new(0),
            line: AtomicI32::new(0),
            channel: AtomicU64::new(0),
        }
    }
    pub fn get(&self) -> OptionContext {
        OptionContext {
            id: self.id.load(Relaxed),
            sequence: self.sequence.load(Relaxed),
            line: self.line.load(Relaxed),
            channel: self.channel.load(Relaxed),
        }
    }
    pub fn set(&self, context: OptionContext) {
        self.id.store(context.id, Relaxed);
        self.sequence.store(context.sequence, Relaxed);
        self.line.store(context.line, Relaxed);
        self.channel.store(context.channel, Relaxed);
    }
}

pub struct VimOption {
    /// The position of the row in the table.
    pub index: i32,
    pub name: &'static CStr,
    pub short_name: Option<&'static CStr>,
    pub flags: AtomicU32,
    /// One bit per `OptionScope`.
    pub scopes: u8,
    pub variable: OptionVariable,
    /// The word that holds the parsed value of an option that is a list of fixed words.
    pub flags_word: Option<&'static OptionFlags>,
    /// The number of the option within each scope, -1 where it does not have the scope.
    pub scope_indices: [isize; 3],
    pub immutable: bool,
    /// The allowed values, empty for options without a list.
    pub values: &'static [&'static CStr],
    pub did_set: Option<DidSetOption>,
    pub expand: Option<ExpandOption>,
    pub default: OptionDefault,
    pub context: ContextCell,
}

impl VimOption {
    /// The type of the option, which is the type of its default.
    pub const fn kind(&self) -> OptionKind {
        self.default.kind()
    }
    pub const fn has_scope(&self, scope: OptionScope) -> bool {
        self.scopes & (1 << scope as u8) != 0
    }
    /// A window or buffer can have a value of its own, else the global value counts.
    pub const fn is_global_local(&self) -> bool {
        !self.scopes.is_power_of_two()
    }
    /// The number of the option among the options of `scope`.
    pub fn scope_index(&self, scope: OptionScope) -> Option<usize> {
        usize::try_from(self.scope_indices[scope as usize]).ok()
    }
    pub fn flags(&self) -> u32 {
        self.flags.load(Relaxed)
    }
    pub fn add_flags(&self, flags: u32) {
        self.flags.fetch_or(flags, Relaxed);
    }
    pub fn clear_flags(&self, flags: u32) {
        self.flags.fetch_and(!flags, Relaxed);
    }
    /// An option of this build that only exists by name.
    pub fn is_hidden(&self) -> bool {
        matches!(self.variable, OptionVariable::Default)
    }
    /// The global value; `None` for a window option, which has none. Text belongs to the option.
    pub fn global_value(&self) -> Option<OptionValue> {
        let data = match self.variable {
            OptionVariable::None => return None,
            OptionVariable::Boolean(option) => OptionData {
                boolean: i32::from(option.get()),
            },
            OptionVariable::Number(option) => OptionData {
                number: option.get(),
            },
            OptionVariable::Text(option) => return Some(text_value(&option.read())),
            OptionVariable::Default => return Some(self.default.get()),
        };
        Some(OptionValue {
            kind: self.kind().code(),
            data,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static WRAPSCAN: BoolOption = BoolOption::new();
    static HISTORY: NumberOption = NumberOption::new();
    static ROWS: [VimOption; 4] = [
        row(0, 1, WRAPSCAN.variable(), OptionDefault::boolean(1)),
        row(1, 5, HISTORY.variable(), OptionDefault::number(10000)),
        row(2, 2, OptionVariable::None, OptionDefault::text(c"auto")),
        row(3, 1, OptionVariable::Default, OptionDefault::text(c"block")),
    ];

    impl OptionDefault {
        fn slot_text(&self) -> Option<crate::option_text::OptionTextRef> {
            match self {
                Self::Text { own, .. } if own.is_initialized() => Some(own.read()),
                _ => None,
            }
        }
    }

    const fn row(
        index: i32,
        scopes: u8,
        variable: OptionVariable,
        default: OptionDefault,
    ) -> VimOption {
        VimOption {
            index,
            name: c"name",
            short_name: None,
            flags: AtomicU32::new(2),
            scopes,
            variable,
            flags_word: None,
            scope_indices: [index as isize, -1, 7],
            immutable: false,
            values: &[],
            did_set: None,
            expand: None,
            default,
            context: ContextCell::new(),
        }
    }

    #[test]
    fn the_default_gives_the_type() {
        let kinds = ROWS.each_ref().map(VimOption::kind);
        assert_eq!(
            kinds,
            [
                OptionKind::Boolean,
                OptionKind::Number,
                OptionKind::String,
                OptionKind::String
            ]
        );
        assert_eq!(kinds.map(OptionKind::code), [0, 1, 2, 2]);
    }

    #[test]
    fn scopes_and_their_numbers() {
        assert!(!ROWS[0].is_global_local() && ROWS[1].is_global_local());
        assert!(ROWS[1].has_scope(OptionScope::Buffer) && !ROWS[1].has_scope(OptionScope::Window));
        assert!(ROWS[2].has_scope(OptionScope::Window) && !ROWS[2].has_scope(OptionScope::Global));
        assert_eq!(ROWS[1].scope_index(OptionScope::Buffer), Some(7));
        assert_eq!(ROWS[1].scope_index(OptionScope::Window), None);
    }

    #[test]
    fn a_row_reaches_its_variable() {
        WRAPSCAN.set(true);
        HISTORY.set(50);
        let kinds = [0, 1].map(|index: usize| ROWS[index].global_value().map(|value| value.kind));
        assert_eq!(kinds, [Some(0), Some(1)]);
        assert_eq!(
            ROWS[1].global_slot(),
            Some(OptionSlot::Number(&HISTORY)),
            "the row stores no copy"
        );
        assert!(ROWS[2].global_value().is_none() && ROWS[2].global_slot().is_none());
    }

    #[test]
    fn a_hidden_option_has_its_default_only() {
        assert!(ROWS[3].is_hidden() && !ROWS[2].is_hidden());
        assert_eq!(ROWS[3].global_value().map(|value| value.kind), Some(2));
        assert!(ROWS[3].global_slot().is_some());
    }

    #[test]
    fn a_default_keeps_its_type() {
        let default = OptionDefault::number(3);
        assert!(!default.set(DefaultValue::Boolean(1)));
        assert!(default.set(DefaultValue::Number(4)));
        assert_eq!(default.kind(), OptionKind::Number);
    }

    #[test]
    fn a_text_default_gets_a_text_of_its_own() {
        let default = OptionDefault::text(c"auto");
        assert!(default.slot_text().is_none(), "the built-in text counts");
        default.make_own();
        assert_eq!(default.slot_text().as_deref(), Some(c"auto"));
        assert!(default.set(DefaultValue::Text(OptionText::copy_of(b"yes:2"))));
        default.make_own();
        assert_eq!(default.slot_text().as_deref(), Some(c"yes:2"));
    }

    #[test]
    fn flags_and_context_are_cells() {
        let row = row(9, 1, OptionVariable::None, OptionDefault::boolean(0));
        row.add_flags(8);
        assert_eq!(row.flags(), 10);
        row.clear_flags(2);
        assert_eq!(row.flags(), 8);
        row.context.set(OptionContext {
            id: 3,
            sequence: 4,
            line: 5,
            channel: 6,
        });
        let context = row.context.get();
        assert_eq!((context.id, context.sequence), (3, 4));
        assert_eq!((context.line, context.channel), (5, 6));
    }
}
