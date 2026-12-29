//! The records of the editor: a buffer, a window, and what the syntax of either needs.
//!
//! A record has the layout of the C struct whose place it takes, because C names hand out its
//! address and that of the cursor in it. Every field that somebody reads has a name and is a cell,
//! so any number of handles may read and write one record. What a field owns, its record alone owns:
//! a new value drops the one before it, and [`Blank::blank`] drops all.
//!
//! [`crate::blocks`] makes the records, [`crate::typed_refs`] names their fields for other crates.

use core::any::Any;
use core::cell::Cell;
use core::mem::{offset_of, size_of};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::rc::Rc;

use crate::arena::{BufferId, FrameId, UndoStepId, WindowId};
use crate::arglist::ArgListName;
use crate::buffer_store::BufferState;
use crate::char_options::GlyphRun;
use crate::columns::Columns;
use crate::deleted_text::DeletedCounts;
use crate::float_config::{BorderLook, FloatFacts};
use crate::group_attributes::GroupAttributes;
use crate::hashtab::KeywordCount;
use crate::line_cache::Lines;
use crate::marktree::META_COUNT;
use crate::namespace_scope::WindowNamespaces;
use crate::option_text::StringOption;
use crate::option_values::{BoolOption, NumberOption};
use crate::options_consts::{
    BUFFER_OPTION_COUNT, FillChars, ListChars, OptionContext, WINDOW_OPTION_COUNT,
};
use crate::screen_grid::{GridView, ScreenGrid};
use crate::terminal_id::TerminalId;
use crate::typed_refs::{BufferTag, Link, MappedKeys, ScopeOwner, SynBlockTag, WhichName};
use crate::{BufferFileId, Position, VisualArea};

/// The place of one value in a record.
pub trait Place {
    type Value;
    fn get(&self) -> Self::Value
    where
        Self::Value: Copy;
    fn replace(&self, value: Self::Value) -> Self::Value;
    /// Stores `value` and drops the one before it.
    fn set(&self, value: Self::Value);
}

impl<T> Place for Cell<T> {
    type Value = T;

    #[inline(always)]
    fn get(&self) -> T
    where
        T: Copy,
    {
        Cell::get(self)
    }

    #[inline(always)]
    fn replace(&self, value: T) -> T {
        Cell::replace(self, value)
    }

    #[inline(always)]
    fn set(&self, value: T) {
        Cell::set(self, value);
    }
}

/// The options lie in atomics because the global ones do, and `:set` treats both alike. Only the
/// main thread stores to those in a record, so two plain accesses are enough for `replace`.
macro_rules! atomic_place {
    ($($cell:ty = $blank:expr => $value:ty, $load:expr, $store:expr;)*) => {$(
        impl Place for $cell {
            type Value = $value;

            #[inline(always)]
            fn get(&self) -> $value {
                $load(self)
            }

            #[inline(always)]
            fn replace(&self, value: $value) -> $value {
                let before = $load(self);
                $store(self, value);
                before
            }

            #[inline(always)]
            fn set(&self, value: $value) {
                $store(self, value);
            }
        }

        impl Blank for $cell {
            fn new_blank() -> Self {
                $blank
            }
            fn blank(&self) {
                $store(self, 0);
            }
        }
    )*};
}
atomic_place! {
    BoolOption = Self::new() => i32, BoolOption::tri_state, BoolOption::set_tri_state;
    NumberOption = Self::new() => i64, NumberOption::get, NumberOption::set;
    AtomicU32 = Self::new(0) => u32, |cell: &AtomicU32| cell.load(Relaxed), |cell: &AtomicU32, value| cell.store(value, Relaxed);
}

/// A part of a record that can be made blank, which is how a record without an entity is.
pub(crate) trait Blank {
    fn new_blank() -> Self;
    /// Makes it blank again and drops what it owned.
    fn blank(&self);
}

/// The value that a field has in memory of zeros, as C's `xcalloc` gives a new record.
pub(crate) trait Zero {
    const ZERO: Self;
}

macro_rules! zero {
    ($($type:ty = $zero:expr;)*) => {$(
        impl Zero for $type {
            const ZERO: Self = $zero;
        }
    )*};
}
zero! {
    bool = false;
    u8 = 0;
    i16 = 0;
    i32 = 0;
    u32 = 0;
    i64 = 0;
    u64 = 0;
    usize = 0;
    WhichName = WhichName::None;
    Columns = Columns::NONE;
    Position = Position { line: 0, col: 0, extra: 0 };
    BufferFileId = BufferFileId { inode: 0, device: 0 };
    KeywordCount = KeywordCount::NONE;
    DeletedCounts = DeletedCounts::NONE;
    OptionContext = OptionContext { id: 0, sequence: 0, line: 0, channel: 0 };
    GridView = GridView { target: None, row: 0, col: 0 };
    FloatFacts = FloatFacts::ZERO;
    BorderLook = BorderLook { attrs: [0; 8], shadow: false };
}

impl<T> Zero for Option<T> {
    const ZERO: Self = None;
}

impl<Tag> Zero for Link<Tag> {
    const ZERO: Self = Self::NONE;
}

impl<T: Zero, const N: usize> Zero for [T; N] {
    const ZERO: Self = [T::ZERO; N];
}

impl<T: Zero> Blank for Cell<T> {
    fn new_blank() -> Self {
        Self::new(T::ZERO)
    }

    #[inline]
    fn blank(&self) {
        self.set(T::ZERO);
    }
}

impl Blank for StringOption {
    fn new_blank() -> Self {
        Self::new()
    }

    fn blank(&self) {
        drop(self.exchange(None));
    }
}

impl Blank for [AtomicBool; 256] {
    fn new_blank() -> Self {
        [const { AtomicBool::new(false) }; 256]
    }

    fn blank(&self) {
        self.iter().for_each(|cell| cell.store(false, Relaxed));
    }
}

/// Fields of the C struct that nobody reads.
type Gap<const N: usize> = Cell<[u8; N]>;

/// One element of an array in a record.
#[inline(always)]
pub(crate) fn element<T, const N: usize>(array: &Cell<[T; N]>, index: usize) -> &Cell<T> {
    let elements: &Cell<[T]> = array;
    &elements.as_slice_of_cells()[index]
}

/// Declares a record: the offset, the name and the type of each field.
macro_rules! record {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident: $size:literal {
            $($at:literal => $field:ident: $type:ty,)*
        }
    ) => {
        $(#[$meta])*
        #[repr(C)]
        $vis struct $name {
            $(pub(crate) $field: $type,)*
        }

        impl Blank for $name {
            fn new_blank() -> Self {
                Self {
                    $($field: Blank::new_blank(),)*
                }
            }

            fn blank(&self) {
                $(Blank::blank(&self.$field);)*
            }
        }

        const _: () = {
            $(assert!(offset_of!($name, $field) == $at, stringify!($field));)*
            assert!(size_of::<$name>() == $size);
        };
    };
}

/// A place of a value that has fields of its own, each of which can be named alone.
macro_rules! cells {
    ($(#[$meta:meta])* $name:ident of $value:ident { $($field:ident: $type:ty,)* }) => {
        $(#[$meta])*
        #[repr(C)]
        pub struct $name {
            $(pub(crate) $field: Cell<$type>,)*
        }

        impl Place for $name {
            type Value = $value;

            #[inline(always)]
            fn get(&self) -> $value {
                $value { $($field: self.$field.get(),)* }
            }

            #[inline(always)]
            fn replace(&self, value: $value) -> $value {
                let before = self.get();
                self.set(value);
                before
            }

            #[inline(always)]
            fn set(&self, value: $value) {
                $(self.$field.set(value.$field);)*
            }
        }

        impl Blank for $name {
            fn new_blank() -> Self {
                Self {
                    $($field: Blank::new_blank(),)*
                }
            }

            fn blank(&self) {
                $(self.$field.blank();)*
            }
        }

        const _: () = {
            assert!(size_of::<$name>() == size_of::<$value>());
            $(assert!(offset_of!($name, $field) == offset_of!($value, $field));)*
        };
    };
}

cells! {
    /// The characters of 'listchars': C `lcs_chars_T`.
    ListCharCells of ListChars {
        eol: u32,
        extends: u32,
        precedes: u32,
        nbsp: u32,
        space: u32,
        tab1: u32,
        tab2: u32,
        tab3: u32,
        leadtab1: u32,
        leadtab2: u32,
        leadtab3: u32,
        lead: u32,
        trail: u32,
        multispace: Option<&'static GlyphRun>,
        leadmultispace: Option<&'static GlyphRun>,
        conceal: u32,
    }
}

cells! {
    /// The characters of 'fillchars'.
    FillCharCells of FillChars { characters: [u32; 21], }
}

cells! {
    /// Where Visual mode was last: C `visualinfo_T`.
    VisualCells of VisualArea {
        start: Position,
        end: Position,
        mode: i32,
        column: i32,
    }
}

record! {
    /// A buffer: C `buf_T`.
    pub struct BufferRecord: 12752 {
        0 => number: Cell<i32>,
        4 => gap_4: Gap<4>,
        8 => lines: Lines,
        120 => next: Cell<Link<BufferTag>>,
        128 => prev: Cell<Link<BufferTag>>,
        136 => windows: Cell<i32>,
        140 => flags: Cell<i32>,
        144 => locked: Cell<i32>,
        148 => split_lock: Cell<i32>,
        152 => read_lock: Cell<i32>,
        156 => gap_156: Gap<4>,
        160 => full_name: StringOption,
        168 => sfname: StringOption,
        176 => shown_name: Cell<WhichName>,
        177 => gap_177: Gap<7>,
        184 => file_id_valid: Cell<bool>,
        185 => gap_185: Gap<7>,
        192 => file_id: Cell<BufferFileId>,
        208 => changed: BoolOption,
        212 => changed_invalid: Cell<bool>,
        213 => gap_213: Gap<11>,
        224 => changedtick: Cell<i64>,
        232 => gap_232: Gap<1>,
        233 => tick_key: Cell<u8>,
        234 => gap_234: Gap<14>,
        248 => last_tick: Cell<i64>,
        256 => last_insert_tick: Cell<i64>,
        264 => last_popup_tick: Cell<i64>,
        272 => saving: Cell<bool>,
        273 => mod_set: Cell<bool>,
        274 => gap_274: Gap<2>,
        276 => mod_top: Cell<i32>,
        280 => mod_bot: Cell<i32>,
        284 => mod_xlines: Cell<i32>,
        288 => gap_288: Gap<24>,
        312 => mod_tick_syn: Cell<u64>,
        320 => mod_tick_decor: Cell<u64>,
        328 => modified_seconds: Cell<i64>,
        336 => modified_nanoseconds: Cell<i64>,
        344 => mtime_read: Cell<i64>,
        352 => mtime_read_ns: Cell<i64>,
        360 => orig_size: Cell<u64>,
        368 => orig_mode: Cell<i32>,
        372 => gap_372: Gap<4>,
        376 => last_used: Cell<i64>,
        384 => gap_384: Gap<1040>,
        1424 => visual: VisualCells,
        1456 => visual_mode_eval: Cell<i32>,
        1460 => gap_1460: Gap<124>,
        1584 => id: Cell<Option<BufferId>>,
        1592 => state: Cell<Option<&'static BufferState>>,
        1600 => gap_1600: Gap<3992>,
        5592 => chartab: Cell<[u64; 4]>,
        5624 => gap_5624: Gap<2080>,
        7704 => op_start: Cell<Position>,
        7716 => op_start_orig: Cell<Position>,
        7728 => op_end: Cell<Position>,
        7740 => marks_read: Cell<bool>,
        7741 => modified_was_set: Cell<bool>,
        7742 => did_filetype: Cell<bool>,
        7743 => keep_filetype: Cell<bool>,
        7744 => au_did_filetype: Cell<bool>,
        7745 => gap_7745: Gap<7>,
        7752 => u_oldhead: Cell<Option<UndoStepId>>,
        7760 => u_newhead: Cell<Option<UndoStepId>>,
        7768 => u_curhead: Cell<Option<UndoStepId>>,
        7776 => u_numhead: Cell<i32>,
        7780 => undo_synced: Cell<bool>,
        7781 => gap_7781: Gap<3>,
        7784 => u_seq_last: Cell<i32>,
        7788 => u_save_nr_last: Cell<i32>,
        7792 => u_seq_cur: Cell<i32>,
        7796 => gap_7796: Gap<4>,
        7800 => u_time_cur: Cell<i64>,
        7808 => u_save_nr_cur: Cell<i32>,
        7812 => gap_7812: Gap<4>,
        7816 => u_line_ptr: StringOption,
        7824 => u_line_lnum: Cell<i32>,
        7828 => u_line_colnr: Cell<i32>,
        7832 => scanned: Cell<bool>,
        7833 => gap_7833: Gap<7>,
        7840 => insert_mode: NumberOption,
        7848 => search_mode: NumberOption,
        7856 => keymap_state: Cell<i16>,
        7858 => gap_7858: Gap<6>,
        7864 => keymap_entries: Cell<Option<MappedKeys>>,
        7880 => gap_7880: Gap<8>,
        7888 => options_initialized: Cell<bool>,
        7889 => gap_7889: Gap<7>,
        7896 => script_contexts: Cell<[OptionContext; BUFFER_OPTION_COUNT]>,
        10104 => autocomplete: BoolOption,
        10108 => autoindent: BoolOption,
        10112 => autoindent_nopaste: BoolOption,
        10116 => gap_10116: Gap<4>,
        10120 => backupcopy: StringOption,
        10128 => backup_flags: Cell<u32>,
        10132 => copyindent: BoolOption,
        10136 => binary: BoolOption,
        10140 => bomb: BoolOption,
        10144 => hidden: StringOption,
        10152 => buftype: StringOption,
        10160 => busy: NumberOption,
        10168 => has_qf_entry: Cell<i32>,
        10172 => listed: BoolOption,
        10176 => channel: NumberOption,
        10184 => cindent: BoolOption,
        10188 => gap_10188: Gap<4>,
        10192 => cinoptions: StringOption,
        10200 => cinkeys: StringOption,
        10208 => cinwords: StringOption,
        10216 => cinscopedecls: StringOption,
        10224 => comments: StringOption,
        10232 => commentstring: StringOption,
        10240 => complete: StringOption,
        10248 => complete_flags: Cell<u32>,
        10252 => gap_10252: Gap<4>,
        10256 => complete_text: StringOption,
        10264 => gap_10264: Gap<16>,
        10280 => completefunc: StringOption,
        10288 => gap_10288: Gap<16>,
        10304 => omnifunc: StringOption,
        10312 => gap_10312: Gap<16>,
        10328 => tagfunc: StringOption,
        10336 => gap_10336: Gap<16>,
        10352 => find_function: StringOption,
        10360 => gap_10360: Gap<16>,
        10376 => eof: BoolOption,
        10380 => eol: BoolOption,
        10384 => fixeol: BoolOption,
        10388 => expandtab: BoolOption,
        10392 => expandtab_nobin: BoolOption,
        10396 => expandtab_nopaste: BoolOption,
        10400 => fileencoding: StringOption,
        10408 => fileformat: StringOption,
        10416 => filetype: StringOption,
        10424 => formatoptions: StringOption,
        10432 => formatlist: StringOption,
        10440 => infercase: BoolOption,
        10444 => gap_10444: Gap<4>,
        10448 => iskeyword: StringOption,
        10456 => define: StringOption,
        10464 => include: StringOption,
        10472 => includeexpr: StringOption,
        10480 => includeexpr_flags: AtomicU32,
        10484 => gap_10484: Gap<4>,
        10488 => indentexpr: StringOption,
        10496 => indentexpr_flags: AtomicU32,
        10500 => gap_10500: Gap<4>,
        10504 => indentkeys: StringOption,
        10512 => formatprg: StringOption,
        10520 => formatexpr: StringOption,
        10528 => formatexpr_flags: AtomicU32,
        10532 => fsync: BoolOption,
        10536 => keyword_program: StringOption,
        10544 => lisp: BoolOption,
        10548 => gap_10548: Gap<4>,
        10552 => lispoptions: StringOption,
        10560 => makeencoding: StringOption,
        10568 => matchpairs: StringOption,
        10576 => modeline: BoolOption,
        10580 => modeline_nobin: BoolOption,
        10584 => modifiable: BoolOption,
        10588 => gap_10588: Gap<4>,
        10592 => nrformats: StringOption,
        10600 => preserveindent: BoolOption,
        10604 => gap_10604: Gap<4>,
        10608 => quoteescape: StringOption,
        10616 => readonly: BoolOption,
        10620 => gap_10620: Gap<4>,
        10624 => shiftwidth: NumberOption,
        10632 => scrollback: NumberOption,
        10640 => smartindent: BoolOption,
        10644 => gap_10644: Gap<4>,
        10648 => soft_tabstop: NumberOption,
        10656 => soft_tabstop_nopaste: NumberOption,
        10664 => suffixesadd: StringOption,
        10672 => swapfile: BoolOption,
        10676 => gap_10676: Gap<4>,
        10680 => synmaxcol: NumberOption,
        10688 => syntax_option: StringOption,
        10696 => tabstop_value: NumberOption,
        10704 => textwidth: NumberOption,
        10712 => textwidth_nobin: NumberOption,
        10720 => textwidth_nopaste: NumberOption,
        10728 => wrapmargin: NumberOption,
        10736 => wrapmargin_nobin: NumberOption,
        10744 => wrapmargin_nopaste: NumberOption,
        10752 => soft_tabstop_text: StringOption,
        10760 => soft_tabstops: Cell<Columns>,
        10768 => soft_tabstop_saved: StringOption,
        10776 => tabstop_text: StringOption,
        10784 => tabstops: Cell<Columns>,
        10792 => keymap: StringOption,
        10800 => grepformat: StringOption,
        10808 => grepprg: StringOption,
        10816 => makeprg: StringOption,
        10824 => errorformat: StringOption,
        10832 => equal_program: StringOption,
        10840 => path: StringOption,
        10848 => autoread: BoolOption,
        10852 => gap_10852: Gap<4>,
        10856 => tags: StringOption,
        10864 => tagcase: StringOption,
        10872 => tag_flags: Cell<u32>,
        10876 => gap_10876: Gap<4>,
        10880 => dictionary: StringOption,
        10888 => diffanchors: StringOption,
        10896 => thesaurus: StringOption,
        10904 => thesaurusfunc: StringOption,
        10912 => gap_10912: Gap<16>,
        10928 => undolevels: NumberOption,
        10936 => undofile: BoolOption,
        10940 => gap_10940: Gap<4>,
        10944 => lispwords: StringOption,
        10952 => indent_rules: Cell<[i32; 37]>,
        11100 => noeol_line: Cell<i32>,
        11104 => start_eof: Cell<i32>,
        11108 => start_eol: Cell<i32>,
        11112 => start_ffc: Cell<i32>,
        11116 => gap_11116: Gap<4>,
        11120 => start_encoding: StringOption,
        11128 => bad_char: Cell<i32>,
        11132 => start_bom: Cell<i32>,
        11136 => gap_11136: Gap<24>,
        11160 => vars: Cell<ScopeOwner>,
        11168 => may_swap: Cell<bool>,
        11169 => warned: Cell<bool>,
        11170 => help: Cell<bool>,
        11171 => spell: Cell<bool>,
        11172 => gap_11172: Gap<4>,
        11176 => prompt_text: StringOption,
        11184 => gap_11184: Gap<32>,
        11216 => prompt_append: Cell<bool>,
        11217 => gap_11217: Gap<3>,
        11220 => prompt_insert: Cell<i32>,
        11224 => gap_11224: Gap<40>,
        11264 => syntax: SyntaxRecord,
        12432 => sign_max: Cell<i32>,
        12436 => signcols_last_max: Cell<i32>,
        12440 => sign_count: Cell<[i32; 9]>,
        12476 => sign_auto: Cell<bool>,
        12477 => gap_12477: Gap<3>,
        12480 => terminal: Cell<Option<TerminalId>>,
        12488 => gap_12488: Gap<8>,
        12496 => mapped_ctrl_c: Cell<i32>,
        12500 => gap_12500: Gap<4>,
        12504 => mark_keys: Cell<u32>,
        12508 => mark_kinds: Cell<[u32; META_COUNT]>,
        12528 => gap_12528: Gap<120>,
        12648 => prev_line_count: Cell<i32>,
        12652 => gap_12652: Gap<4>,
        12656 => update_channels_size: Cell<usize>,
        12664 => gap_12664: Gap<16>,
        12680 => update_callbacks_size: Cell<usize>,
        12688 => gap_12688: Gap<16>,
        12704 => deleted: Cell<DeletedCounts>,
        12744 => flush_count: Cell<i32>,
        12748 => gap_12748: Gap<4>,
    }
}

record! {
    /// A window: C `win_T`, and behind it three words of ours.
    pub struct WindowRecord: 11016 {
        0 => handle: Cell<i32>,
        4 => gap_4: Gap<4>,
        8 => buffer: Cell<Link<BufferTag>>,
        16 => syntax: Cell<Link<SynBlockTag>>,
        24 => ns_hl: Cell<i32>,
        28 => winhl_namespace: Cell<i32>,
        32 => ns_hl_active: Cell<i32>,
        36 => gap_36: Gap<4>,
        40 => ns_hl_attr: Cell<Option<&'static GroupAttributes>>,
        48 => namespaces: Cell<WindowNamespaces>,
        56 => gap_56: Gap<36>,
        92 => normal_attr: Cell<i32>,
        96 => normalnc_attr: Cell<i32>,
        100 => highlight_update: Cell<i32>,
        104 => prev: Cell<Option<WindowId>>,
        112 => next: Cell<Option<WindowId>>,
        120 => locked: Cell<bool>,
        121 => gap_121: Gap<7>,
        128 => frame: Cell<Option<FrameId>>,
        136 => cursor: Cell<Position>,
        148 => curswant: Cell<i32>,
        152 => set_curswant: Cell<i32>,
        156 => cursorline_row: Cell<i32>,
        160 => last_cursorline: Cell<i32>,
        164 => old_visual_mode: Cell<u8>,
        165 => gap_165: Gap<3>,
        168 => old_cursor_lnum: Cell<i32>,
        172 => old_cursor_fcol: Cell<i32>,
        176 => old_cursor_lcol: Cell<i32>,
        180 => old_visual_lnum: Cell<i32>,
        184 => old_visual_col: Cell<i32>,
        188 => old_curswant: Cell<i32>,
        192 => last_cursor_lnum_rnu: Cell<i32>,
        196 => gap_196: Gap<4>,
        200 => list_chars: ListCharCells,
        280 => fill_chars: FillCharCells,
        364 => topline: Cell<i32>,
        368 => topline_was_set: Cell<u8>,
        369 => gap_369: Gap<3>,
        372 => topfill: Cell<i32>,
        376 => old_topfill: Cell<i32>,
        380 => botfill: Cell<bool>,
        381 => old_botfill: Cell<bool>,
        382 => gap_382: Gap<2>,
        384 => leftcol: Cell<i32>,
        388 => skipcol: Cell<i32>,
        392 => last_topline: Cell<i32>,
        396 => last_topfill: Cell<i32>,
        400 => last_leftcol: Cell<i32>,
        404 => last_skipcol: Cell<i32>,
        408 => last_width: Cell<i32>,
        412 => last_height: Cell<i32>,
        416 => row: Cell<i32>,
        420 => height: Cell<i32>,
        424 => prev_row: Cell<i32>,
        428 => prev_height: Cell<i32>,
        432 => status_height: Cell<i32>,
        436 => bar_height: Cell<i32>,
        440 => col: Cell<i32>,
        444 => width: Cell<i32>,
        448 => hsep: Cell<i32>,
        452 => vsep: Cell<i32>,
        456 => saved_topline: Cell<i32>,
        460 => corrected_topline: Cell<i32>,
        464 => saved_cursor: Cell<Position>,
        476 => corrected_cursor: Cell<Position>,
        488 => fix_cursor_pending: Cell<bool>,
        489 => gap_489: Gap<3>,
        492 => row_offset: Cell<i32>,
        496 => col_offset: Cell<i32>,
        500 => view_height: Cell<i32>,
        504 => view_width: Cell<i32>,
        508 => height_request: Cell<i32>,
        512 => width_request: Cell<i32>,
        516 => border_adj: Cell<[i32; 4]>,
        532 => outer_height: Cell<i32>,
        536 => outer_width: Cell<i32>,
        540 => valid: Cell<i32>,
        544 => valid_cursor: Cell<Position>,
        556 => valid_leftcol: Cell<i32>,
        560 => valid_skipcol: Cell<i32>,
        564 => viewport_invalid: Cell<bool>,
        565 => gap_565: Gap<3>,
        568 => viewport_topline: Cell<i32>,
        572 => viewport_botline: Cell<i32>,
        576 => viewport_topfill: Cell<i32>,
        580 => viewport_skipcol: Cell<i32>,
        584 => cline_height: Cell<i32>,
        588 => cline_folded: Cell<bool>,
        589 => gap_589: Gap<3>,
        592 => cline_row: Cell<i32>,
        596 => virtual_column: Cell<i32>,
        600 => wrow: Cell<i32>,
        604 => wcol: Cell<i32>,
        608 => botline: Cell<i32>,
        612 => empty_rows: Cell<i32>,
        616 => filler_rows: Cell<i32>,
        620 => lines_valid: Cell<i32>,
        624 => gap_624: Gap<8>,
        632 => drawn_rows: Cell<i32>,
        636 => gap_636: Gap<4>,
        640 => fold_count: Cell<i32>,
        644 => gap_644: Gap<20>,
        664 => fold_manual: Cell<bool>,
        665 => foldinvalid: Cell<bool>,
        666 => gap_666: Gap<2>,
        668 => nrwidth: Cell<i32>,
        672 => sign_width: Cell<i32>,
        676 => min_sign_width: Cell<i32>,
        680 => max_sign_width: Cell<i32>,
        684 => redraw_type: Cell<i32>,
        688 => upd_rows: Cell<i32>,
        692 => redraw_top: Cell<i32>,
        696 => redraw_bot: Cell<i32>,
        700 => redr_status: Cell<bool>,
        701 => border_redraw: Cell<bool>,
        702 => redr_statuscol: Cell<bool>,
        703 => gap_703: Gap<1>,
        704 => display_tick: Cell<u64>,
        712 => stl_cursor: Cell<Position>,
        724 => stl_virtcol: Cell<i32>,
        728 => stl_topline: Cell<i32>,
        732 => stl_line_count: Cell<i32>,
        736 => stl_topfill: Cell<i32>,
        740 => stl_empty: Cell<u8>,
        741 => gap_741: Gap<3>,
        744 => stl_recording: Cell<i32>,
        748 => stl_state: Cell<i32>,
        752 => stl_visual_mode: Cell<i32>,
        756 => stl_visual_pos: Cell<Position>,
        768 => alt_fnum: Cell<i32>,
        772 => gap_772: Gap<4>,
        776 => alist: Cell<Option<ArgListName>>,
        784 => arg_index: Cell<i32>,
        788 => arg_idx_invalid: Cell<i32>,
        792 => localdir: StringOption,
        800 => prevdir: StringOption,
        808 => options: WindowOptionRecord,
        2448 => new_options: WindowOptionRecord,
        4088 => colorcolumns: Cell<Columns>,
        4096 => cursorline_flags: Cell<u8>,
        4097 => gap_4097: Gap<3>,
        4100 => briopt_min: Cell<i32>,
        4104 => briopt_shift: Cell<i32>,
        4108 => briopt_sbr: Cell<bool>,
        4109 => gap_4109: Gap<3>,
        4112 => briopt_list: Cell<i32>,
        4116 => briopt_vcol: Cell<i32>,
        4120 => scbind_pos: Cell<i32>,
        4124 => gap_4124: Gap<28>,
        4152 => vars: Cell<ScopeOwner>,
        4160 => pcmark: Cell<Position>,
        4172 => prev_pcmark: Cell<Position>,
        4184 => gap_4184: Gap<4808>,
        8992 => changelist_index: Cell<i32>,
        8996 => gap_8996: Gap<1308>,
        10304 => gridview: Cell<GridView>,
        10320 => grid: Cell<Option<&'static ScreenGrid>>,
        10328 => gap_10328: Gap<88>,
        10416 => pos_changed: Cell<bool>,
        10417 => floating: Cell<bool>,
        10418 => float_info: Cell<bool>,
        10419 => gap_10419: Gap<5>,
        10424 => float_facts: Cell<FloatFacts>,
        10440 => border_look: Cell<BorderLook>,
        10476 => gap_10476: Gap<428>,
        10904 => fraction: Cell<i32>,
        10908 => prev_fraction_row: Cell<i32>,
        10912 => nrwidth_lines: Cell<i32>,
        10916 => statuscol_line_count: Cell<i32>,
        10920 => nrwidth_width: Cell<i32>,
        10924 => gap_10924: Gap<4>,
        10928 => llist: Cell<usize>,
        10936 => llist_ref: Cell<usize>,
        10944 => gap_10944: Gap<48>,
        10992 => id: Cell<Option<WindowId>>,
        11000 => is_listed: Cell<bool>,
        11001 => is_live: Cell<bool>,
        11002 => gap_11002: Gap<6>,
        11008 => shown_in: Cell<Option<&'static BufferState>>,
    }
}

record! {
    /// The options of a window: C `winopt_T`.
    pub(crate) struct WindowOptionRecord: 1640 {
        0 => arabic: BoolOption,
        4 => breakindent: BoolOption,
        8 => briopt: StringOption,
        16 => diff: BoolOption,
        20 => gap_20: Gap<4>,
        24 => foldcolumn: StringOption,
        32 => p_eiw: StringOption,
        40 => saved_foldcolumn: StringOption,
        48 => foldenable: BoolOption,
        52 => saved_foldenable: BoolOption,
        56 => foldignore: StringOption,
        64 => foldlevel: NumberOption,
        72 => saved_foldlevel: NumberOption,
        80 => foldmethod: StringOption,
        88 => saved_foldmethod: StringOption,
        96 => foldminlines: NumberOption,
        104 => foldnestmax: NumberOption,
        112 => foldexpr: StringOption,
        120 => foldtext: StringOption,
        128 => foldmarker: StringOption,
        136 => linebreak: BoolOption,
        140 => list: BoolOption,
        144 => number: BoolOption,
        148 => relativenumber: BoolOption,
        152 => virtualedit: StringOption,
        160 => virtual_flags: Cell<u32>,
        164 => gap_164: Gap<4>,
        168 => numberwidth: NumberOption,
        176 => fixbuf: BoolOption,
        180 => fixheight: BoolOption,
        184 => fixwidth: BoolOption,
        188 => preview: BoolOption,
        192 => lhistory: NumberOption,
        200 => rightleft: BoolOption,
        204 => gap_204: Gap<4>,
        208 => rlcmd: StringOption,
        216 => scroll: NumberOption,
        224 => smoothscroll: BoolOption,
        228 => spell: BoolOption,
        232 => cursorcolumn: BoolOption,
        236 => cursorline: BoolOption,
        240 => cursorline_option: StringOption,
        248 => colorcolumn: StringOption,
        256 => showbreak: StringOption,
        264 => statuscolumn: StringOption,
        272 => statusline: StringOption,
        280 => winbar: StringOption,
        288 => scrollbind: BoolOption,
        292 => option_diff_saved: Cell<i32>,
        296 => saved_scrollbind: BoolOption,
        300 => wrap: BoolOption,
        304 => saved_wrap: BoolOption,
        308 => gap_308: Gap<4>,
        312 => concealcursor: StringOption,
        320 => conceal: NumberOption,
        328 => cursorbind: BoolOption,
        332 => saved_cursorbind: BoolOption,
        336 => sign_option: StringOption,
        344 => sidescrolloff: NumberOption,
        352 => scrolloff: NumberOption,
        360 => highlight: StringOption,
        368 => listchars: StringOption,
        376 => fillchars: StringOption,
        384 => blend: NumberOption,
        392 => wrap_flags: AtomicU32,
        396 => statusline_flags: AtomicU32,
        400 => winbar_flags: AtomicU32,
        404 => foldexpr_flags: AtomicU32,
        408 => foldtext_flags: AtomicU32,
        412 => gap_412: Gap<4>,
        416 => script_contexts: Cell<[OptionContext; WINDOW_OPTION_COUNT]>,
    }
}

record! {
    /// What the syntax of a buffer or a window needs: C `synblock_T`.
    pub struct SyntaxRecord: 1168 {
        0 => keywords: Cell<KeywordCount>,
        296 => keywords_ignore_case: Cell<KeywordCount>,
        592 => gap_592: Gap<200>,
        792 => languages: Cell<Option<Rc<Box<dyn Any>>>>,
        800 => gap_800: Gap<16>,
        816 => midwords: [AtomicBool; 256],
        1072 => midwords_multibyte: StringOption,
        1080 => cap_pattern: StringOption,
        1088 => cap_program: Cell<Option<Rc<Box<dyn Any>>>>,
        1096 => spell_file: StringOption,
        1104 => spell_language: StringOption,
        1112 => spelloptions: StringOption,
        1120 => spell_options: Cell<u32>,
        1124 => cjk: Cell<i32>,
        1128 => gap_1128: Gap<32>,
        1160 => iskeyword: StringOption,
    }
}
