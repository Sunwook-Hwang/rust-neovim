//! Safe Rust global editor state replacing C-ported `SyncCell` statics and
//! `reovim_upcall_*_ptr()` raw-pointer shims.
//!
//! Only non-C-ABI-exported scalar globals (verified absent from LuaJIT
//! `ffi.cdef` and `globals_no_mangle_narrow_verify.py` `KEPT_STATICS`) live
//! here. All accessors are 100% Safe Rust.

use std::sync::atomic::{
    AtomicBool, AtomicI32, AtomicI64, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering,
};

use crate::Position;
use crate::options_consts::OptionContext;

/// A `pos_T` global held as three relaxed atomics. Editor state is only touched
/// from the main thread, so a whole-value `get`/`set` is never torn in practice;
/// the atomics just make the static `Sync` without `unsafe`.
pub struct PositionCell {
    line: AtomicI32,
    col: AtomicI32,
    extra: AtomicI32,
}

impl PositionCell {
    const fn new() -> Self {
        Self {
            line: AtomicI32::new(0),
            col: AtomicI32::new(0),
            extra: AtomicI32::new(0),
        }
    }

    /// Current value.
    #[inline]
    pub fn get(&self) -> Position {
        Position {
            line: self.line.load(Ordering::Relaxed),
            col: self.col.load(Ordering::Relaxed),
            extra: self.extra.load(Ordering::Relaxed),
        }
    }

    /// Replace the value.
    #[inline]
    pub fn set(&self, pos: Position) {
        self.line.store(pos.line, Ordering::Relaxed);
        self.col.store(pos.col, Ordering::Relaxed);
        self.extra.store(pos.extra, Ordering::Relaxed);
    }

    /// Read-modify-write the value.
    #[inline]
    pub fn update(&self, f: impl FnOnce(&mut Position)) {
        let mut pos = self.get();
        f(&mut pos);
        self.set(pos);
    }
}

/// The script, and the line of it, that a command belongs to: relaxed atomics like [`PositionCell`].
pub struct ScriptCell {
    id: AtomicI32,
    sequence: AtomicI32,
    line: AtomicI32,
    channel: AtomicU64,
}

impl ScriptCell {
    const fn new() -> Self {
        Self {
            id: AtomicI32::new(0),
            sequence: AtomicI32::new(0),
            line: AtomicI32::new(0),
            channel: AtomicU64::new(0),
        }
    }

    #[inline]
    pub fn get(&self) -> OptionContext {
        OptionContext {
            id: self.id(),
            sequence: self.sequence.load(Ordering::Relaxed),
            line: self.line.load(Ordering::Relaxed),
            channel: self.channel.load(Ordering::Relaxed),
        }
    }

    #[inline]
    pub fn set(&self, script: OptionContext) {
        self.set_id(script.id);
        self.sequence.store(script.sequence, Ordering::Relaxed);
        self.line.store(script.line, Ordering::Relaxed);
        self.channel.store(script.channel, Ordering::Relaxed);
    }

    /// The number of the script; below zero for what is not a file, such as a modeline.
    #[inline]
    pub fn id(&self) -> i32 {
        self.id.load(Ordering::Relaxed)
    }

    #[inline]
    pub fn set_id(&self, id: i32) {
        self.id.store(id, Ordering::Relaxed);
    }

    /// Commands belong to `script` until the guard ends.
    #[inline]
    pub fn enter(&'static self, script: OptionContext) -> ScriptScope {
        let scope = self.restore_on_drop();
        self.set(script);
        scope
    }

    /// Puts back what is there now when the guard ends.
    #[inline]
    pub fn restore_on_drop(&'static self) -> ScriptScope {
        ScriptScope {
            cell: self,
            before: self.get(),
        }
    }
}

/// See [`ScriptCell::enter`].
#[must_use]
pub struct ScriptScope {
    cell: &'static ScriptCell,
    before: OptionContext,
}

impl Drop for ScriptScope {
    #[inline]
    fn drop(&mut self) {
        self.cell.set(self.before);
    }
}

/// The script that runs (`current_sctx`).
pub static CURRENT_SCRIPT: ScriptCell = ScriptCell::new();

/// Parsed word of a flag-list option (`flags_varname` in `spec/options.lua`): one bit per
/// item of the option's `values` list, kept in step with the string value by its
/// `did_set` callback.
///
/// `repr(transparent)` over the atomic, so `Option<&'static OptionFlags>` in the
/// `options[]` table has the layout of C's nullable `unsigned *flags_var`.
#[repr(transparent)]
pub struct OptionFlags(AtomicU32);

impl OptionFlags {
    /// A word with no item set.
    pub const fn new() -> Self {
        Self(AtomicU32::new(0))
    }

    /// Current value.
    #[inline]
    pub fn get(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }

    /// Replace the value.
    #[inline]
    pub fn set(&self, flags: u32) {
        self.0.store(flags, Ordering::Relaxed);
    }

    /// Whether any bit of `mask` is set.
    #[inline]
    pub fn intersects(&self, mask: u32) -> bool {
        self.get() & mask != 0
    }

    /// Address of the word, for the undo slot table and the buffer-option copy table.
    #[inline]
    pub const fn as_ptr(&self) -> *mut u32 {
        self.0.as_ptr()
    }
}

impl Default for OptionFlags {
    fn default() -> Self {
        Self::new()
    }
}

/// Global `'backupcopy'` items (`bkc_flags`).
pub static BKC_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'belloff'` items (`bo_flags`).
pub static BO_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'clipboard'` items (`cb_flags`).
pub static CB_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'completeitemalign'` items (`cia_flags`).
pub static CIA_FLAGS: OptionFlags = OptionFlags::new();
/// `'casemap'` (`cmp_flags`).
pub static CMP_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'completeopt'` items (`cot_flags`).
pub static COT_FLAGS: OptionFlags = OptionFlags::new();
/// `'display'` (`dy_flags`).
pub static DY_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'foldopen'` items (`fdo_flags`).
pub static FDO_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'jumpoptions'` items (`jop_flags`).
pub static JOP_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'redrawdebug'` items (`rdb_flags`).
pub static RDB_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'spelloptions'` items (`spo_flags`).
pub static SPO_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'sessionoptions'` items (`ssop_flags`).
pub static SSOP_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'switchbuf'` items (`swb_flags`).
pub static SWB_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'tagcase'` items (`tc_flags`).
pub static TC_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'tabclose'` items (`tcl_flags`).
pub static TCL_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'termpastefilter'` items (`tpf_flags`).
pub static TPF_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'virtualedit'` items (`ve_flags`).
pub static VE_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'viewoptions'` items (`vop_flags`).
pub static VOP_FLAGS: OptionFlags = OptionFlags::new();
/// Global `'wildoptions'` items (`wop_flags`).
pub static WOP_FLAGS: OptionFlags = OptionFlags::new();

/// A completion-popup selection requested by an external UI through
/// `nvim_select_popupmenu_item()` (`pum_want`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PumWant {
    /// Request pending; Insert/Cmdline-mode completion clears it once applied.
    pub active: bool,
    /// Item index to select, `-1` for none.
    pub item: i32,
    /// Insert the item's text into the buffer/cmdline.
    pub insert: bool,
    /// End completion after selecting.
    pub finish: bool,
}

/// [`PumWant`] held as relaxed atomics (main-thread state, `Sync` without `unsafe`).
pub struct PumWantCell {
    active: AtomicBool,
    item: AtomicI32,
    insert: AtomicBool,
    finish: AtomicBool,
}

impl PumWantCell {
    const fn new() -> Self {
        Self {
            active: AtomicBool::new(false),
            item: AtomicI32::new(0),
            insert: AtomicBool::new(false),
            finish: AtomicBool::new(false),
        }
    }

    /// Current request.
    #[inline]
    pub fn get(&self) -> PumWant {
        PumWant {
            active: self.active.load(Ordering::Relaxed),
            item: self.item.load(Ordering::Relaxed),
            insert: self.insert.load(Ordering::Relaxed),
            finish: self.finish.load(Ordering::Relaxed),
        }
    }

    /// Replace the request.
    #[inline]
    pub fn set(&self, want: PumWant) {
        self.active.store(want.active, Ordering::Relaxed);
        self.item.store(want.item, Ordering::Relaxed);
        self.insert.store(want.insert, Ordering::Relaxed);
        self.finish.store(want.finish, Ordering::Relaxed);
    }

    /// Mark the request consumed, keeping its other fields.
    #[inline]
    pub fn clear_active(&self) {
        self.active.store(false, Ordering::Relaxed);
    }
}

/// Pending external-UI popup-menu selection (`pum_want`).
pub static PUM_WANT: PumWantCell = PumWantCell::new();

static LAST_MODE: AtomicU32 = AtomicU32::new(u32::from_le_bytes(*b"n\0\0\0"));

/// Short mode name (`mode()` form) that ModeChanged last reported (`last_mode`),
/// NUL-padded; byte 3 is always NUL.
#[inline]
pub fn last_mode() -> [u8; 4] {
    LAST_MODE.load(Ordering::Relaxed).to_le_bytes()
}

/// Record `mode` (at most 3 bytes; longer input is truncated) as the mode
/// ModeChanged last reported.
#[inline]
pub fn set_last_mode(mode: &[u8]) {
    let mut bytes = [0u8; 4];
    let len = mode.len().min(3);
    bytes[..len].copy_from_slice(&mode[..len]);
    LAST_MODE.store(u32::from_le_bytes(bytes), Ordering::Relaxed);
}

/// Capacity of the `'showcmd'` buffer, including its terminating NUL.
pub const SHOWCMD_BUF_LEN: usize = 41;

static SHOWCMD_BUF: [AtomicU8; SHOWCMD_BUF_LEN] = [const { AtomicU8::new(0) }; SHOWCMD_BUF_LEN];

/// Snapshot of the NUL-terminated `'showcmd'` text (`showcmd_buf`).
#[inline]
pub fn showcmd_buf() -> [u8; SHOWCMD_BUF_LEN] {
    core::array::from_fn(|i| SHOWCMD_BUF[i].load(Ordering::Relaxed))
}

/// Read-modify-write the `'showcmd'` buffer; `f` must keep it NUL-terminated.
#[inline]
pub fn update_showcmd_buf<R>(f: impl FnOnce(&mut [u8; SHOWCMD_BUF_LEN]) -> R) -> R {
    let mut buf = showcmd_buf();
    let result = f(&mut buf);
    for (cell, byte) in SHOWCMD_BUF.iter().zip(buf) {
        cell.store(byte, Ordering::Relaxed);
    }
    result
}

static BREAKAT: [AtomicU8; 256] = [const { AtomicU8::new(0) }; 256];

/// Whether 'linebreak' may wrap after the byte `c` (`breakat_flags[c]`).
#[inline]
pub fn is_breakat(c: u8) -> bool {
    BREAKAT[usize::from(c)].load(Ordering::Relaxed) != 0
}

/// Make exactly the bytes of the `'breakat'` value break characters.
pub fn set_breakat(chars: &[u8]) {
    for cell in &BREAKAT {
        cell.store(0, Ordering::Relaxed);
    }
    for &c in chars {
        BREAKAT[usize::from(c)].store(1, Ordering::Relaxed);
    }
}

/// The 256 one-byte entries behind [`is_breakat`], for callers that still index by pointer.
#[inline]
pub fn breakat_table() -> *const u8 {
    BREAKAT.as_ptr().cast()
}

static LANGMAP_MAPCHAR: [AtomicU8; 256] = [const { AtomicU8::new(0) }; 256];

/// `'langmap'` translation of the single-byte character `c` (`langmap_mapchar[c]`).
#[inline]
pub fn langmap_mapchar(c: u8) -> u8 {
    LANGMAP_MAPCHAR[usize::from(c)].load(Ordering::Relaxed)
}

/// Make `'langmap'` translate the single-byte character `from` to `to`.
#[inline]
pub fn set_langmap_mapchar(from: u8, to: u8) {
    LANGMAP_MAPCHAR[usize::from(from)].store(to, Ordering::Relaxed);
}

/// Reset the single-byte `'langmap'` table to identity (`langmap_init()`).
#[inline]
pub fn reset_langmap_mapchar() {
    for (c, cell) in (0..=u8::MAX).zip(&LANGMAP_MAPCHAR) {
        cell.store(c, Ordering::Relaxed);
    }
}

/// One part of the Insert-mode submode message that showmode draws as
/// `-- {Pre}{Mode} {Extra}` (`edit_submode`, `edit_submode_pre`, `edit_submode_extra`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditSubmode {
    /// Main submode text, e.g. ` Keyword completion (^N^P)`; showmode only
    /// draws the submode line while this is set.
    Mode = 0,
    /// Prefix drawn before [`EditSubmode::Mode`], e.g. ` Adding`.
    Pre = 1,
    /// Status drawn after it, e.g. `match 1 of 3`.
    Extra = 2,
}

std::thread_local! {
    static RUNNING_POLLS: core::cell::Cell<i32> = const { core::cell::Cell::new(0) };
}

/// How many polls of the main loop of this thread run (`main_loop.recursive`). Whoever finds one must
/// not poll: the loop cannot be entered twice.
#[inline]
pub fn running_polls() -> i32 {
    RUNNING_POLLS.get()
}

#[inline]
pub fn set_running_polls(polls: i32) {
    RUNNING_POLLS.set(polls);
}

std::thread_local! {
    static EDIT_SUBMODE_TEXT: core::cell::RefCell<[Option<std::ffi::CString>; 3]> =
        const { core::cell::RefCell::new([None, None, None]) };
}

/// Copy of one submode message part, `None` when unset.
#[inline]
pub fn edit_submode(part: EditSubmode) -> Option<std::ffi::CString> {
    EDIT_SUBMODE_TEXT.with_borrow(|parts| parts[part as usize].clone())
}

/// Whether a submode message part is set.
#[inline]
pub fn has_edit_submode(part: EditSubmode) -> bool {
    EDIT_SUBMODE_TEXT.with_borrow(|parts| parts[part as usize].is_some())
}

/// Set (`Some`) or clear (`None`) a submode message part; the text is copied.
#[inline]
pub fn set_edit_submode(part: EditSubmode, text: Option<&core::ffi::CStr>) {
    EDIT_SUBMODE_TEXT.with_borrow_mut(|parts| parts[part as usize] = text.map(Into::into));
}

/// `cedit_key`: the key of 'cedit' that opens the command-line window, -1 for none.
static CEDIT_KEY: AtomicI32 = AtomicI32::new(-1);
pub fn cedit_key() -> i32 {
    CEDIT_KEY.load(Ordering::Relaxed)
}
pub fn set_cedit_key(key: i32) {
    CEDIT_KEY.store(key, Ordering::Relaxed);
}
static CHDIR_BY_AUTOCHDIR: AtomicBool = AtomicBool::new(false);

/// Why the current directory last changed outside a `:cd`-family command
/// (`last_chdir_reason`): `Some(c"autochdir")` after 'autochdir' moved it,
/// `None` once a `:cd`-family command or a window/tab switch changed it.
#[inline]
pub fn last_chdir_reason() -> Option<&'static core::ffi::CStr> {
    CHDIR_BY_AUTOCHDIR
        .load(Ordering::Relaxed)
        .then_some(c"autochdir")
}

/// Record whether 'autochdir' made the last directory change.
#[inline]
pub fn set_chdir_by_autochdir(value: bool) {
    CHDIR_BY_AUTOCHDIR.store(value, Ordering::Relaxed);
}

/// Highlight attrs of the `User1`..`User9` groups for `%1*`..`%9*` in
/// 'statusline' and friends, one table per window state.
pub struct UserHlAttrs([AtomicI32; 9]);

impl UserHlAttrs {
    const fn new() -> Self {
        Self([const { AtomicI32::new(0) }; 9])
    }

    /// Attr for `User{index + 1}`; `index` must be below 9.
    #[inline]
    pub fn get(&self, index: usize) -> i32 {
        self.0[index].load(Ordering::Relaxed)
    }

    /// Store the attr for `User{index + 1}`; `index` must be below 9.
    #[inline]
    pub fn set(&self, index: usize, attr: i32) {
        self.0[index].store(attr, Ordering::Relaxed);
    }
}

/// `User1`..`User9` attrs for the current window's status line (`highlight_user`).
pub static HIGHLIGHT_USER: UserHlAttrs = UserHlAttrs::new();

/// `User1`..`User9` attrs combined with `StatusLineNC` for other windows'
/// status lines (`highlight_stlnc`).
pub static HIGHLIGHT_STLNC: UserHlAttrs = UserHlAttrs::new();

/// An owned, optional C string global (a C `char *` that is either NULL or
/// an allocated string). Values are copied in and out; no borrow outlives a call.
pub struct CStringCell(std::sync::Mutex<Option<std::ffi::CString>>);

impl CStringCell {
    const fn new() -> Self {
        Self(std::sync::Mutex::new(None))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<std::ffi::CString>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Copy of the current string.
    #[inline]
    pub fn get(&self) -> Option<std::ffi::CString> {
        self.lock().clone()
    }

    /// Whether a string is set.
    #[inline]
    pub fn is_set(&self) -> bool {
        self.lock().is_some()
    }

    /// Store `value`, returning the previous string.
    #[inline]
    pub fn replace(&self, value: Option<std::ffi::CString>) -> Option<std::ffi::CString> {
        core::mem::replace(&mut *self.lock(), value)
    }

    /// Clear the string, returning it.
    #[inline]
    pub fn take(&self) -> Option<std::ffi::CString> {
        self.lock().take()
    }
}

/// An immutable C string inside a shared buffer. Clones share the allocation,
/// so one name can sit in several globals and outlive a replaced global
/// without being copied.
#[derive(Clone)]
pub struct SharedCStr {
    buf: std::sync::Arc<[u8]>,
    start: usize,
    len: usize,
}

impl SharedCStr {
    /// Pack the present `names` NUL-terminated into one allocation, letting
    /// `edit` rewrite each name's bytes in place first.
    pub fn pack<const N: usize>(
        names: [Option<&[u8]>; N],
        mut edit: impl FnMut(usize, &mut [u8]),
    ) -> [Option<Self>; N] {
        let total = names.iter().flatten().map(|n| n.len() + 1).sum::<usize>();
        let mut buf: std::sync::Arc<[u8]> = std::iter::repeat_n(0u8, total).collect();
        let mut spans = [None; N];
        let bytes = std::sync::Arc::get_mut(&mut buf).expect("fresh buffer is unique");
        let mut at = 0;
        for (i, name) in names.iter().enumerate() {
            if let Some(name) = name {
                let len = name.iter().position(|&b| b == 0).unwrap_or(name.len());
                let slot = &mut bytes[at..at + len];
                slot.copy_from_slice(&name[..len]);
                edit(i, slot);
                spans[i] = Some((at, len));
                at += name.len() + 1;
            }
        }
        spans.map(|span| {
            span.map(|(start, len)| Self {
                buf: std::sync::Arc::clone(&buf),
                start,
                len,
            })
        })
    }

    /// A single shared copy of `name`.
    pub fn new(name: &core::ffi::CStr) -> Self {
        let [Some(shared)] = Self::pack([Some(name.to_bytes())], |_, _| {}) else {
            unreachable!("a present name is packed");
        };
        shared
    }

    /// The string.
    #[inline]
    pub fn as_c_str(&self) -> &core::ffi::CStr {
        core::ffi::CStr::from_bytes_with_nul(&self.buf[self.start..=self.start + self.len])
            .expect("packed name is NUL-terminated without interior NUL")
    }
}

/// A global holding an optional [`SharedCStr`] (a C `char *` global).
pub struct SharedCStrCell(std::sync::Mutex<Option<SharedCStr>>);

impl SharedCStrCell {
    const fn new() -> Self {
        Self(std::sync::Mutex::new(None))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<SharedCStr>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The current string (shares its allocation).
    #[inline]
    pub fn get(&self) -> Option<SharedCStr> {
        self.lock().clone()
    }

    /// Store `value`, returning the previous string.
    #[inline]
    pub fn replace(&self, value: Option<SharedCStr>) -> Option<SharedCStr> {
        core::mem::replace(&mut *self.lock(), value)
    }
}

/// File name for the running autocommand, `<afile>` (`autocmd_fname`).
/// Expanding `<afile>` replaces it with the full path.
pub static AUTOCMD_FNAME: SharedCStrCell = SharedCStrCell::new();

/// Name the running autocommand pattern matched, `<amatch>` (`autocmd_match`).
pub static AUTOCMD_MATCH: SharedCStrCell = SharedCStrCell::new();

/// Default file encoding taken from the locale at startup, `"utf-8"` when the
/// locale names none (`fenc_default`); `'encoding'`-like options use it for `"default"`.
pub static FENC_DEFAULT: CStringCell = CStringCell::new();

/// Global current directory, remembered while a window or tab page has a
/// local directory so leaving it can go back (`globaldir`).
pub static GLOBALDIR: CStringCell = CStringCell::new();

/// Where `:cd -` goes (`prev_dir`).
pub static PREVIOUS_GLOBALDIR: CStringCell = CStringCell::new();

/// Last executed `:` command line, the `":` register (`last_cmdline`).
pub static LAST_CMDLINE: CStringCell = CStringCell::new();

/// Command line just entered; becomes [`LAST_CMDLINE`] once it has run
/// (`new_last_cmdline`).
pub static NEW_LAST_CMDLINE: CStringCell = CStringCell::new();

/// `:` command line that `.` repeats (`repeat_cmdline`).
pub static REPEAT_CMDLINE: CStringCell = CStringCell::new();

/// First error message given while `assert_fails()` runs its command
/// (`emsg_assert_fails_msg`); cleared when `assert_fails()` returns.
pub static EMSG_ASSERT_FAILS_MSG: CStringCell = CStringCell::new();

/// Script or function name where that error happened
/// (`emsg_assert_fails_context`), matched by `assert_fails()`'s fifth argument.
pub static EMSG_ASSERT_FAILS_CONTEXT: CStringCell = CStringCell::new();

/// Start of the Visual area (`VIsual`); the other end is the cursor. Only
/// meaningful while Visual mode is active or for `gv`-style reselection.
pub static VISUAL: PositionCell = PositionCell::new();

/// Cursor position when CursorMoved/CursorMovedI last fired (`last_cursormoved`);
/// `line = 0` forces the next check to fire.
pub static LAST_CURSORMOVED: PositionCell = PositionCell::new();

/// Cursor position kept across text formatting/indenting (`saved_cursor`;
/// `line == 0` = unused). Mark adjustment shifts it like a mark.
pub static SAVED_CURSOR: PositionCell = PositionCell::new();

/// Cursor position of a middle-click paste that restarts Insert mode
/// (`where_paste_started`; `line == 0` = none). Insert mode starts from here.
pub static WHERE_PASTE_STARTED: PositionCell = PositionCell::new();

/// Where the current Insert-mode session started (`Insstart`); backspacing over
/// the start, `CTRL-G u`, and indent changes move it.
pub static INSSTART: PositionCell = PositionCell::new();

/// Where the current Insert-mode session originally started (`Insstart_orig`);
/// unlike `Insstart` it is not moved by backspacing over the start.
pub static INSSTART_ORIG: PositionCell = PositionCell::new();

static SUB_NSUBS: AtomicI32 = AtomicI32::new(0);
static SUB_NLINES: AtomicI32 = AtomicI32::new(0);
static KEY_STUFFED: AtomicBool = AtomicBool::new(false);
static DEBUG_TICK: AtomicI32 = AtomicI32::new(0);
static CMDWIN_TYPE: AtomicI32 = AtomicI32::new(0);
static CMDWIN_RESULT: AtomicI32 = AtomicI32::new(0);
static MOUSE_GRID: AtomicI32 = AtomicI32::new(0);
static MOUSE_ROW: AtomicI32 = AtomicI32::new(0);
static MOUSE_COL: AtomicI32 = AtomicI32::new(0);
static MOD_MASK: AtomicI32 = AtomicI32::new(0);
static EXMODE_ACTIVE: AtomicBool = AtomicBool::new(false);
static DO_PROFILING: AtomicI32 = AtomicI32::new(0);
static DISABLE_FOLD_UPDATE: AtomicI32 = AtomicI32::new(0);
static STDIN_FD: AtomicI32 = AtomicI32::new(-1);
static SWAP_EXISTS_ACTION: AtomicI32 = AtomicI32::new(0);
static DEBUG_BACKTRACE_LEVEL: AtomicI32 = AtomicI32::new(0);
static SKIP_REDRAW: AtomicBool = AtomicBool::new(false);
static UPDATING_SCREEN: AtomicBool = AtomicBool::new(false);
static CLEAR_CMDLINE: AtomicBool = AtomicBool::new(false);
static MODE_DISPLAYED: AtomicBool = AtomicBool::new(false);
static ARROW_USED: AtomicBool = AtomicBool::new(false);
static DO_REDRAW: AtomicBool = AtomicBool::new(false);
static EX_NORMAL_BUSY: AtomicI32 = AtomicI32::new(0);
static POSTPONED_SPLIT: AtomicI32 = AtomicI32::new(0);
static REDRAW_MODE: AtomicBool = AtomicBool::new(false);
static REG_RECORDING: AtomicI32 = AtomicI32::new(0);
static MOTION_FORCE: AtomicI32 = AtomicI32::new(0);
static NO_HLSEARCH: AtomicBool = AtomicBool::new(false);
static STOP_INSERT_MODE: AtomicBool = AtomicBool::new(false);
static CMD_SILENT: AtomicBool = AtomicBool::new(false);
static FULL_SCREEN: AtomicBool = AtomicBool::new(false);
static NO_SMARTCASE: AtomicBool = AtomicBool::new(false);
static DOLLAR_VCOL: AtomicI32 = AtomicI32::new(-1);
static EMBEDDED_MODE: AtomicBool = AtomicBool::new(false);
static EMSG_ON_DISPLAY: AtomicBool = AtomicBool::new(false);
static EX_NESTING_LEVEL: AtomicI32 = AtomicI32::new(0);
static HEADLESS_MODE: AtomicBool = AtomicBool::new(false);
static INS_AT_EOL: AtomicBool = AtomicBool::new(false);
static MSG_DIDANY: AtomicBool = AtomicBool::new(false);
static MSG_DIDOUT: AtomicBool = AtomicBool::new(false);
static MSG_EXT_SKIP_FLUSH: AtomicBool = AtomicBool::new(false);
static NORMAL_SP: AtomicI32 = AtomicI32::new(-1);
static OLD_INDENT: AtomicI32 = AtomicI32::new(0);
static REPLACE_OFFSET: AtomicI32 = AtomicI32::new(0);
static STDIN_ISATTY: AtomicBool = AtomicBool::new(true);
static VISUAL_RESELECT: AtomicI32 = AtomicI32::new(0);
static AUTOCMD_NO_ENTER: AtomicI32 = AtomicI32::new(0);
static AUTOCMD_NO_LEAVE: AtomicI32 = AtomicI32::new(0);
static DEBUG_MODE: AtomicBool = AtomicBool::new(false);
static DID_ENDIF: AtomicBool = AtomicBool::new(false);
static G_DO_TAGPREVIEW: AtomicI32 = AtomicI32::new(0);
static IGNORE_SCRIPT: AtomicBool = AtomicBool::new(false);
static LISTCMD_BUSY: AtomicBool = AtomicBool::new(false);
static OPCOUNT: AtomicI32 = AtomicI32::new(0);
static REG_EXECUTING: AtomicI32 = AtomicI32::new(0);
static SKIP_UPDATE_TOPLINE: AtomicBool = AtomicBool::new(false);
static STL_SYNTAX: AtomicI32 = AtomicI32::new(0);
static VGETC_BUSY: AtomicI32 = AtomicI32::new(0);
static CMDLINE_WAS_LAST_DRAWN: AtomicBool = AtomicBool::new(false);
static DIDSET_VIM: AtomicBool = AtomicBool::new(false);
static DIDSET_VIMRUNTIME: AtomicBool = AtomicBool::new(false);
static DIFF_CONTEXT: AtomicI32 = AtomicI32::new(6);
static EX_NO_REPRINT: AtomicBool = AtomicBool::new(false);
static INFO_MESSAGE: AtomicBool = AtomicBool::new(false);
static MAY_GARBAGE_COLLECT: AtomicBool = AtomicBool::new(false);
static NEED_FILEINFO: AtomicBool = AtomicBool::new(false);
static NO_ABBR: AtomicBool = AtomicBool::new(true);
static NO_ZERO_MAPPING: AtomicI32 = AtomicI32::new(0);
static READONLYMODE: AtomicBool = AtomicBool::new(false);
static STDOUT_ISATTY: AtomicBool = AtomicBool::new(true);
static SWAP_EXISTS_DID_QUIT: AtomicBool = AtomicBool::new(false);
static USED_STDIN: AtomicBool = AtomicBool::new(false);
static AUTOCMD_BUFNR: AtomicI32 = AtomicI32::new(0);
static DEBUG_BREAK_LEVEL: AtomicI32 = AtomicI32::new(-1);
static EMSG_NOREDIR: AtomicBool = AtomicBool::new(false);
static EMSG_SEVERE: AtomicI32 = AtomicI32::new(0);
static EMSG_SKIP: AtomicI32 = AtomicI32::new(0);
static MAPPED_CTRL_C: AtomicI32 = AtomicI32::new(0);
static MSG_HIST_OFF: AtomicBool = AtomicBool::new(false);
static MSG_LISTDO_OVERWRITE: AtomicI32 = AtomicI32::new(0);
static NEED_CHECK_TIMESTAMPS: AtomicBool = AtomicBool::new(false);
static NEED_HIGHLIGHT_CHANGED: AtomicBool = AtomicBool::new(true);
static RESTART_VISUAL_SELECT: AtomicI32 = AtomicI32::new(0);
static SEARCH_FIRST_LINE: AtomicI32 = AtomicI32::new(0);
static UI_CLIENT_ERROR_EXIT: AtomicI32 = AtomicI32::new(-1);
static UI_CLIENT_EXIT_STATUS: AtomicI32 = AtomicI32::new(0);
static V_DYING: AtomicI32 = AtomicI32::new(0);
static VGETC_CHAR: AtomicI32 = AtomicI32::new(0);
static VGETC_MOD_MASK: AtomicI32 = AtomicI32::new(0);
static WANT_GARBAGE_COLLECT: AtomicBool = AtomicBool::new(false);
static ARG_HAD_LAST: AtomicBool = AtomicBool::new(false);
static AUTOCMD_FNAME_FULL: AtomicI32 = AtomicI32::new(0);
static CALLED_VIM_BEEP: AtomicBool = AtomicBool::new(false);
static CTERM_NORMAL_BG_COLOR: AtomicI32 = AtomicI32::new(0);
static CTERM_NORMAL_FG_COLOR: AtomicI32 = AtomicI32::new(0);
static DEBUG_DID_MSG: AtomicI32 = AtomicI32::new(0);
static DID_OUTOFMEM_MSG: AtomicBool = AtomicBool::new(false);
static DID_SYNCBIND: AtomicBool = AtomicBool::new(false);
static DIFF_FOLDCOLUMN: AtomicI32 = AtomicI32::new(2);
static DIFF_NEED_SCROLLBIND: AtomicBool = AtomicBool::new(false);
static EX_EXITVAL: AtomicI32 = AtomicI32::new(0);
static FORCE_RESTART_EDIT: AtomicI32 = AtomicI32::new(0);
static G_MIN_LOG_LEVEL: AtomicI32 = AtomicI32::new(3);
static G_TAG_AT_CURSOR: AtomicI32 = AtomicI32::new(0);
static NO_CHECK_TIMESTAMPS: AtomicI32 = AtomicI32::new(0);
static PENDING_END_REG_EXECUTING: AtomicI32 = AtomicI32::new(0);
static POSTPONED_SPLIT_TAB: AtomicI32 = AtomicI32::new(0);
static REDIR_REG: AtomicI32 = AtomicI32::new(0);
static VISUAL_SELECT_EXCLU_ADJ: AtomicI32 = AtomicI32::new(0);
static VISUAL_SELECT_REG: AtomicI32 = AtomicI32::new(0);
static EDIT_SUBMODE_HIGHL: AtomicI32 = AtomicI32::new(0);
static INCLUDE_LINK: AtomicI32 = AtomicI32::new(0);
static INCLUDE_NONE: AtomicI32 = AtomicI32::new(0);
static KEEP_HELP_FLAG: AtomicBool = AtomicBool::new(false);
static MAPTICK: AtomicI32 = AtomicI32::new(0);
static MOUSE_PAST_BOTTOM: AtomicBool = AtomicBool::new(false);
static MSG_EXT_SKIP_VERBOSE: AtomicBool = AtomicBool::new(false);
static MSG_GRID_SCROLL_DISCOUNT: AtomicI32 = AtomicI32::new(0);
static MSG_SCROLLED_AT_FLUSH: AtomicI32 = AtomicI32::new(0);
static MSG_SCROLLED_IGN: AtomicBool = AtomicBool::new(false);
static NEED_RETHROW: AtomicBool = AtomicBool::new(false);
static PENDING_EXMODE_ACTIVE: AtomicBool = AtomicBool::new(false);
static REDIR_VNAME: AtomicI32 = AtomicI32::new(0);
static REDO_VISUAL_BUSY: AtomicI32 = AtomicI32::new(0);
static RESIZING_SCREEN: AtomicBool = AtomicBool::new(false);
static SEARCHCMDLEN: AtomicI32 = AtomicI32::new(0);
static SKIP_WIN_FIX_SCROLL: AtomicBool = AtomicBool::new(false);
static TYPEBUF_WAS_EMPTY: AtomicI32 = AtomicI32::new(0);
static U_SYNC_ONCE: AtomicI32 = AtomicI32::new(0);
static UI_CLIENT_ATTACHED: AtomicBool = AtomicBool::new(false);
static CTRL_C_INTERRUPTS: AtomicBool = AtomicBool::new(true);
static DID_EMSG_SYNTAX: AtomicBool = AtomicBool::new(false);
static DID_SOURCE_PACKAGES: AtomicBool = AtomicBool::new(false);
static DID_WAIT_RETURN: AtomicBool = AtomicBool::new(false);
static KEEP_MSG_HL_ID: AtomicI32 = AtomicI32::new(0);
static MAX_ALIST_ID: AtomicI32 = AtomicI32::new(0);
static MSG_EXT_OVERWRITE: AtomicBool = AtomicBool::new(false);
static NS_HL_GLOBAL: AtomicI32 = AtomicI32::new(0);
static NS_HL_ACTIVE: AtomicI32 = AtomicI32::new(0);
static NS_HL_FAST: AtomicI32 = AtomicI32::new(-1);
static NS_HL_WIN: AtomicI32 = AtomicI32::new(-1);
static PROVIDER_CALL_NESTING: AtomicI32 = AtomicI32::new(0);
static RESEL_VISUAL_LINE_COUNT: AtomicI32 = AtomicI32::new(0);
static RESEL_VISUAL_MODE: AtomicI32 = AtomicI32::new(0);
static RESEL_VISUAL_VCOL: AtomicI32 = AtomicI32::new(0);
static RU_COL: AtomicI32 = AtomicI32::new(0);
static SKIP_WIN_FIX_CURSOR: AtomicBool = AtomicBool::new(false);
static TABPAGE_MOVE_DISALLOWED: AtomicI32 = AtomicI32::new(0);
static UI_REFRESH_CMDHEIGHT: AtomicBool = AtomicBool::new(true);
static VIM_IGNORED: AtomicI32 = AtomicI32::new(0);
static ARENA_ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static CALLED_EMSG: AtomicI32 = AtomicI32::new(0);
static EMSG_ASSERT_FAILS_LNUM: AtomicI64 = AtomicI64::new(0);
static MOUSE_SCROLL_LINES: AtomicI64 = AtomicI64::new(3);
static MOUSE_SCROLL_COLUMNS: AtomicI64 = AtomicI64::new(6);
static GRID_LINE_BUF_SIZE: AtomicUsize = AtomicUsize::new(0);
static MUST_REDRAW: AtomicI32 = AtomicI32::new(0);
static TSLUA_QUERY_PARSE_COUNT: AtomicU64 = AtomicU64::new(0);
static VISUAL_MODE: AtomicI32 = AtomicI32::new(b'v' as i32);
static AI_COL: AtomicI32 = AtomicI32::new(0);
static CMDLINE_STAR: AtomicI32 = AtomicI32::new(0);
static CMDMSG_RL: AtomicBool = AtomicBool::new(false);
static CURBUF_SPLICE_PENDING: AtomicI32 = AtomicI32::new(0);
static END_COMMENT_PENDING: AtomicI32 = AtomicI32::new(0);
static HIGHLIGHT_MATCH: AtomicI32 = AtomicI32::new(0);
static LINES_LEFT: AtomicI32 = AtomicI32::new(-1);
static NEED_MAKETITLE: AtomicI32 = AtomicI32::new(1);
static NO_U_SYNC: AtomicI32 = AtomicI32::new(0);
static ORIG_LINE_COUNT: AtomicI32 = AtomicI32::new(0);
static SEARCH_HL_HAS_CURSOR_LNUM: AtomicI32 = AtomicI32::new(0);
static AUTOCMD_BUSY: AtomicI32 = AtomicI32::new(0);
static CAN_SI: AtomicBool = AtomicBool::new(false);
static CAN_SI_BACK: AtomicBool = AtomicBool::new(false);
static DID_AI: AtomicBool = AtomicBool::new(false);
static DID_SI: AtomicBool = AtomicBool::new(false);
static INHIBIT_DELETE_COUNT: AtomicI32 = AtomicI32::new(0);
static KM_STOPSEL: AtomicBool = AtomicBool::new(false);
static MAGIC_OVERRULED: AtomicI32 = AtomicI32::new(0);
static RU_WID: AtomicI32 = AtomicI32::new(0);
static SEARCH_LAST_LINE: AtomicI32 = AtomicI32::new(i32::MAX);
static SILENT_MODE: AtomicBool = AtomicBool::new(false);
static VR_LINES_CHANGED: AtomicI32 = AtomicI32::new(0);
static CMDWIN_LEVEL: AtomicI32 = AtomicI32::new(0);
static GLOBAL_BUSY: AtomicI32 = AtomicI32::new(0);
static MSG_SCROLL: AtomicI32 = AtomicI32::new(0);
static REDRAW_CMDLINE: AtomicBool = AtomicBool::new(false);
static REDRAWING_CMDLINE: AtomicBool = AtomicBool::new(false);
static SAVE_P_LS: AtomicI32 = AtomicI32::new(-1);
static SAVE_P_WMH: AtomicI32 = AtomicI32::new(-1);
static EMSG_OFF: AtomicI32 = AtomicI32::new(0);
static MSG_COL: AtomicI32 = AtomicI32::new(0);
static MSG_SILENT: AtomicI32 = AtomicI32::new(0);
static RESTART_EDIT: AtomicI32 = AtomicI32::new(0);
static REDRAW_TABLINE: AtomicBool = AtomicBool::new(false);
static CLIPBOARD_GIVEN: AtomicBool = AtomicBool::new(false);
static NORMAL_FG: AtomicI32 = AtomicI32::new(-1);
static NORMAL_BG: AtomicI32 = AtomicI32::new(-1);
static INCLUDE_DEFAULT: AtomicI32 = AtomicI32::new(0);
static DID_CURSORHOLD: AtomicBool = AtomicBool::new(true);
static REDRAWING_DISABLED: AtomicI32 = AtomicI32::new(0);
static TRYLEVEL: AtomicI32 = AtomicI32::new(0);
static DID_THROW: AtomicBool = AtomicBool::new(false);
static NEED_WAIT_RETURN: AtomicBool = AtomicBool::new(false);
static NO_WAIT_RETURN: AtomicI32 = AtomicI32::new(0);
static MSG_SCROLLED: AtomicI32 = AtomicI32::new(0);
static MSG_ROW: AtomicI32 = AtomicI32::new(0);
static FORCE_ABORT: AtomicBool = AtomicBool::new(false);
static DID_EMSG: AtomicI32 = AtomicI32::new(0);
static GOT_INT: AtomicBool = AtomicBool::new(false);
static POSTPONED_SPLIT_FLAGS: AtomicI32 = AtomicI32::new(0);
static EMSG_SILENT: AtomicI32 = AtomicI32::new(0);
static IN_ASSERT_FAILS: AtomicBool = AtomicBool::new(false);
static NEED_CLR_EOS: AtomicBool = AtomicBool::new(false);
static MSG_NOWAIT: AtomicBool = AtomicBool::new(false);
static MSG_NO_MORE: AtomicBool = AtomicBool::new(false);
static EXEC_FROM_REG: AtomicBool = AtomicBool::new(false);
static CHECK_CSTACK: AtomicBool = AtomicBool::new(false);
static QUIT_MORE: AtomicBool = AtomicBool::new(false);
static STDERR_ISATTY: AtomicBool = AtomicBool::new(true);
static RECOVERYMODE: AtomicBool = AtomicBool::new(false);
static UI_CLIENT_FORWARD_STDIN: AtomicBool = AtomicBool::new(false);
static DID_CHECK_TIMESTAMPS: AtomicBool = AtomicBool::new(false);
static BANGREDO: AtomicBool = AtomicBool::new(false);
static TYPEBUF_WAS_FILLED: AtomicBool = AtomicBool::new(false);
static MOUSE_PAST_EOL: AtomicBool = AtomicBool::new(false);
static DID_SWAPWRITE_MSG: AtomicBool = AtomicBool::new(false);
static REG_RECORDED: AtomicI32 = AtomicI32::new(0);
static KM_STARTSEL: AtomicBool = AtomicBool::new(false);
static MOUSE_DRAGGING: AtomicI32 = AtomicI32::new(0);
static VISUAL_SELECT: AtomicBool = AtomicBool::new(false);
static FINISH_OP: AtomicBool = AtomicBool::new(false);
static VIRTUAL_OP: AtomicI32 = AtomicI32::new(VirtualOp::Unset as i32);
static ALLOW_KEYS: AtomicI32 = AtomicI32::new(0);
static T_COLORS: AtomicI32 = AtomicI32::new(256);
static KEY_TYPED: AtomicBool = AtomicBool::new(false);
static CMDLINE_ROW: AtomicI32 = AtomicI32::new(0);
static SECURE: AtomicI32 = AtomicI32::new(0);
static SANDBOX: AtomicI32 = AtomicI32::new(0);
static EXITING: AtomicBool = AtomicBool::new(false);
static GARBAGE_COLLECT_AT_EXIT: AtomicBool = AtomicBool::new(false);
static MSG_DID_SCROLL: AtomicBool = AtomicBool::new(false);
static MUST_REDRAW_PUM: AtomicBool = AtomicBool::new(false);
static NEED_DIFF_REDRAW: AtomicBool = AtomicBool::new(false);
static REDIR_OFF: AtomicBool = AtomicBool::new(false);
static NVIM_TESTING: AtomicBool = AtomicBool::new(false);
static SUPPRESS_ERRTHROW: AtomicBool = AtomicBool::new(false);
static WILD_MENU_SHOWING: AtomicI32 = AtomicI32::new(0);
static REDRAW_NOT_ALLOWED: AtomicBool = AtomicBool::new(false);
static VISUAL_ACTIVE: AtomicBool = AtomicBool::new(false);
static SPELL_REDRAW_LNUM: AtomicI32 = AtomicI32::new(0);
static UI_EVENT_NS_ID: AtomicU32 = AtomicU32::new(0);
static REPEAT_LUAREF: AtomicI32 = AtomicI32::new(-2);
static CURRENT_UI: AtomicU64 = AtomicU64::new(0);
static NLUA_DISABLE_PRELOAD: AtomicBool = AtomicBool::new(false);
static MSG_GRID_POS: AtomicI32 = AtomicI32::new(0);
static UI_CLIENT_CHANNEL_ID: AtomicU64 = AtomicU64::new(0);

/// Number of substitutions performed by the last `:substitute` / spell-replace.
#[inline]
pub fn sub_nsubs() -> i32 {
    SUB_NSUBS.load(Ordering::Relaxed)
}

/// Set the substitution count (`sub_nsubs`).
#[inline]
pub fn set_sub_nsubs(value: i32) {
    SUB_NSUBS.store(value, Ordering::Relaxed);
}

/// Increment `sub_nsubs` by `delta` (wrapping, matching C `int` arithmetic).
#[inline]
pub fn add_sub_nsubs(delta: i32) {
    SUB_NSUBS.fetch_add(delta, Ordering::Relaxed);
}

/// Number of lines modified by the last `:substitute` / spell-replace.
#[inline]
pub fn sub_nlines() -> i32 {
    SUB_NLINES.load(Ordering::Relaxed)
}

/// Set the substituted-line count (`sub_nlines`).
#[inline]
pub fn set_sub_nlines(value: i32) {
    SUB_NLINES.store(value, Ordering::Relaxed);
}

/// Increment `sub_nlines` by `delta` (wrapping, matching C `int` arithmetic).
#[inline]
pub fn add_sub_nlines(delta: i32) {
    SUB_NLINES.fetch_add(delta, Ordering::Relaxed);
}

/// Whether the last key was read from the stuffbuff (`KeyStuffed`).
#[inline]
pub fn key_stuffed() -> bool {
    KEY_STUFFED.load(Ordering::Relaxed)
}

/// Set whether the last key was read from the stuffbuff (`KeyStuffed`).
#[inline]
pub fn set_key_stuffed(value: bool) {
    KEY_STUFFED.store(value, Ordering::Relaxed);
}

/// Breakpoint generation counter (`debug_tick`).
#[inline]
pub fn debug_tick() -> i32 {
    DEBUG_TICK.load(Ordering::Relaxed)
}

/// Increment `debug_tick` by 1 (wrapping).
#[inline]
pub fn inc_debug_tick() {
    DEBUG_TICK.fetch_add(1, Ordering::Relaxed);
    update_lines_watched();
}

static LINES_WATCHED: AtomicBool = AtomicBool::new(false);

/// Whether something looks at each line before it runs: 'verbose' of 12 or more, a profile, the debugger,
/// or breakpoints that are or were there.
#[inline]
pub fn lines_watched() -> bool {
    LINES_WATCHED.load(Ordering::Relaxed)
}

/// Sets 'verbose'.
pub fn set_verbose(value: i64) {
    crate::option_values::VERBOSE.set(value);
    update_lines_watched();
}

/// To call after a change of anything that [`lines_watched`] stands for.
pub fn update_lines_watched() {
    let watched = crate::option_values::VERBOSE.get() >= 12
        || do_profiling() == 1
        || debug_tick() != 0
        || debug_break_level() >= 0;
    LINES_WATCHED.store(watched, Ordering::Relaxed);
}

/// Active command-line window type (`cmdwin_type`, 0 when inactive).
#[inline]
pub fn cmdwin_type() -> i32 {
    CMDWIN_TYPE.load(Ordering::Relaxed)
}

/// Set active command-line window type (`cmdwin_type`).
#[inline]
pub fn set_cmdwin_type(value: i32) {
    CMDWIN_TYPE.store(value, Ordering::Relaxed);
}

/// Command-line window exit result (`cmdwin_result`).
#[inline]
pub fn cmdwin_result() -> i32 {
    CMDWIN_RESULT.load(Ordering::Relaxed)
}

/// Set command-line window exit result (`cmdwin_result`).
#[inline]
pub fn set_cmdwin_result(value: i32) {
    CMDWIN_RESULT.store(value, Ordering::Relaxed);
}

/// Last mouse event grid id (`mouse_grid`).
#[inline]
pub fn mouse_grid() -> i32 {
    MOUSE_GRID.load(Ordering::Relaxed)
}

/// Set last mouse event grid id (`mouse_grid`).
#[inline]
pub fn set_mouse_grid(value: i32) {
    MOUSE_GRID.store(value, Ordering::Relaxed);
}

/// Last mouse event row (`mouse_row`).
#[inline]
pub fn mouse_row() -> i32 {
    MOUSE_ROW.load(Ordering::Relaxed)
}

/// Set last mouse event row (`mouse_row`).
#[inline]
pub fn set_mouse_row(value: i32) {
    MOUSE_ROW.store(value, Ordering::Relaxed);
}

/// Last mouse event column (`mouse_col`).
#[inline]
pub fn mouse_col() -> i32 {
    MOUSE_COL.load(Ordering::Relaxed)
}

/// Set last mouse event column (`mouse_col`).
#[inline]
pub fn set_mouse_col(value: i32) {
    MOUSE_COL.store(value, Ordering::Relaxed);
}

/// Current key modifier bitmask (`mod_mask`).
#[inline]
pub fn mod_mask() -> i32 {
    MOD_MASK.load(Ordering::Relaxed)
}

/// Set current key modifier bitmask (`mod_mask`).
#[inline]
pub fn set_mod_mask(value: i32) {
    MOD_MASK.store(value, Ordering::Relaxed);
}

/// The lines and columns of one step of the mouse wheel, from 'mousescroll'.
#[inline]
pub fn mouse_scroll_steps() -> (i64, i64) {
    (
        MOUSE_SCROLL_LINES.load(Ordering::Relaxed),
        MOUSE_SCROLL_COLUMNS.load(Ordering::Relaxed),
    )
}

/// Sets the lines and columns of one step of the mouse wheel.
#[inline]
pub fn set_mouse_scroll_steps(lines: i64, columns: i64) {
    MOUSE_SCROLL_LINES.store(lines, Ordering::Relaxed);
    MOUSE_SCROLL_COLUMNS.store(columns, Ordering::Relaxed);
}

/// Whether Ex mode is currently active (`exmode_active`).
#[inline]
pub fn exmode_active() -> bool {
    EXMODE_ACTIVE.load(Ordering::Relaxed)
}

/// Set whether Ex mode is currently active (`exmode_active`).
#[inline]
pub fn set_exmode_active(value: bool) {
    EXMODE_ACTIVE.store(value, Ordering::Relaxed);
}

/// Profiling mode flag (`do_profiling`).
#[inline]
pub fn do_profiling() -> i32 {
    DO_PROFILING.load(Ordering::Relaxed)
}

/// Set profiling mode flag (`do_profiling`).
#[inline]
pub fn set_do_profiling(value: i32) {
    DO_PROFILING.store(value, Ordering::Relaxed);
    update_lines_watched();
}

/// Nesting count disabling fold updates (`disable_fold_update`).
#[inline]
pub fn disable_fold_update() -> i32 {
    DISABLE_FOLD_UPDATE.load(Ordering::Relaxed)
}

/// Increment/decrement `disable_fold_update` by `delta`.
#[inline]
pub fn add_disable_fold_update(delta: i32) {
    DISABLE_FOLD_UPDATE.fetch_add(delta, Ordering::Relaxed);
}

/// File descriptor for reading stdin (`stdin_fd`, default `-1`).
#[inline]
pub fn stdin_fd() -> i32 {
    STDIN_FD.load(Ordering::Relaxed)
}

/// Set file descriptor for reading stdin (`stdin_fd`).
#[inline]
pub fn set_stdin_fd(value: i32) {
    STDIN_FD.store(value, Ordering::Relaxed);
}

/// Swap-file exists action (`swap_exists_action`).
#[inline]
pub fn swap_exists_action() -> i32 {
    SWAP_EXISTS_ACTION.load(Ordering::Relaxed)
}

/// Set swap-file exists action (`swap_exists_action`).
#[inline]
pub fn set_swap_exists_action(value: i32) {
    SWAP_EXISTS_ACTION.store(value, Ordering::Relaxed);
}

/// Debugger backtrace frame level (`debug_backtrace_level`).
#[inline]
pub fn debug_backtrace_level() -> i32 {
    DEBUG_BACKTRACE_LEVEL.load(Ordering::Relaxed)
}

/// Set debugger backtrace frame level (`debug_backtrace_level`).
#[inline]
pub fn set_debug_backtrace_level(value: i32) {
    DEBUG_BACKTRACE_LEVEL.store(value, Ordering::Relaxed);
}

/// Whether to skip the next redraw (`skip_redraw`).
#[inline]
pub fn skip_redraw() -> bool {
    SKIP_REDRAW.load(Ordering::Relaxed)
}

/// Set whether to skip the next redraw (`skip_redraw`).
#[inline]
pub fn set_skip_redraw(value: bool) {
    SKIP_REDRAW.store(value, Ordering::Relaxed);
}

/// Whether `update_screen` is currently executing (`updating_screen`).
#[inline]
pub fn updating_screen() -> bool {
    UPDATING_SCREEN.load(Ordering::Relaxed)
}

/// Set whether `update_screen` is currently executing (`updating_screen`).
#[inline]
pub fn set_updating_screen(value: bool) {
    UPDATING_SCREEN.store(value, Ordering::Relaxed);
}

/// Whether the command line needs to be cleared (`clear_cmdline`).
#[inline]
pub fn clear_cmdline() -> bool {
    CLEAR_CMDLINE.load(Ordering::Relaxed)
}

/// Set whether the command line needs to be cleared (`clear_cmdline`).
#[inline]
pub fn set_clear_cmdline(value: bool) {
    CLEAR_CMDLINE.store(value, Ordering::Relaxed);
}

/// Whether a mode message is currently displayed (`mode_displayed`).
#[inline]
pub fn mode_displayed() -> bool {
    MODE_DISPLAYED.load(Ordering::Relaxed)
}

/// Set whether a mode message is currently displayed (`mode_displayed`).
#[inline]
pub fn set_mode_displayed(value: bool) {
    MODE_DISPLAYED.store(value, Ordering::Relaxed);
}

/// Whether an arrow key was used in Insert mode (`arrow_used`).
#[inline]
pub fn arrow_used() -> bool {
    ARROW_USED.load(Ordering::Relaxed)
}

/// Set whether an arrow key was used in Insert mode (`arrow_used`).
#[inline]
pub fn set_arrow_used(value: bool) {
    ARROW_USED.store(value, Ordering::Relaxed);
}

/// Whether a screen redraw has been requested (`do_redraw`).
#[inline]
pub fn do_redraw() -> bool {
    DO_REDRAW.load(Ordering::Relaxed)
}

/// Set whether a screen redraw has been requested (`do_redraw`).
#[inline]
pub fn set_do_redraw(value: bool) {
    DO_REDRAW.store(value, Ordering::Relaxed);
}

/// Nesting count of `:normal` execution (`ex_normal_busy`).
#[inline]
pub fn ex_normal_busy() -> i32 {
    EX_NORMAL_BUSY.load(Ordering::Relaxed)
}

/// Set nesting count of `:normal` execution (`ex_normal_busy`).
#[inline]
pub fn set_ex_normal_busy(value: i32) {
    EX_NORMAL_BUSY.store(value, Ordering::Relaxed);
}

/// Increment/decrement `ex_normal_busy` by `delta`.
#[inline]
pub fn add_ex_normal_busy(delta: i32) {
    EX_NORMAL_BUSY.fetch_add(delta, Ordering::Relaxed);
}

/// Postponed window split height (`postponed_split`).
#[inline]
pub fn postponed_split() -> i32 {
    POSTPONED_SPLIT.load(Ordering::Relaxed)
}

/// Set postponed window split height (`postponed_split`).
#[inline]
pub fn set_postponed_split(value: i32) {
    POSTPONED_SPLIT.store(value, Ordering::Relaxed);
}

/// Whether the mode line needs to be redrawn (`redraw_mode`).
#[inline]
pub fn redraw_mode() -> bool {
    REDRAW_MODE.load(Ordering::Relaxed)
}

/// Set whether the mode line needs to be redrawn (`redraw_mode`).
#[inline]
pub fn set_redraw_mode(value: bool) {
    REDRAW_MODE.store(value, Ordering::Relaxed);
}

/// Register currently being recorded (`reg_recording`, 0 when inactive).
#[inline]
pub fn reg_recording() -> i32 {
    REG_RECORDING.load(Ordering::Relaxed)
}

/// Set register currently being recorded (`reg_recording`).
#[inline]
pub fn set_reg_recording(value: i32) {
    REG_RECORDING.store(value, Ordering::Relaxed);
}

/// Forced motion type (`motion_force`).
#[inline]
pub fn motion_force() -> i32 {
    MOTION_FORCE.load(Ordering::Relaxed)
}

/// Set forced motion type (`motion_force`).
#[inline]
pub fn set_motion_force(value: i32) {
    MOTION_FORCE.store(value, Ordering::Relaxed);
}

/// Whether `:nohlsearch` temporarily suppresses search highlighting (`no_hlsearch`).
#[inline]
pub fn no_hlsearch() -> bool {
    NO_HLSEARCH.load(Ordering::Relaxed)
}

/// Set whether `:nohlsearch` temporarily suppresses search highlighting (`no_hlsearch`).
#[inline]
pub fn set_no_hlsearch(value: bool) {
    NO_HLSEARCH.store(value, Ordering::Relaxed);
}

/// Whether Insert mode should stop (`stop_insert_mode`).
#[inline]
pub fn stop_insert_mode() -> bool {
    STOP_INSERT_MODE.load(Ordering::Relaxed)
}

/// Set whether Insert mode should stop (`stop_insert_mode`).
#[inline]
pub fn set_stop_insert_mode(value: bool) {
    STOP_INSERT_MODE.store(value, Ordering::Relaxed);
}

/// Whether the current command line is silent (`cmd_silent`).
#[inline]
pub fn cmd_silent() -> bool {
    CMD_SILENT.load(Ordering::Relaxed)
}

/// Set whether the current command line is silent (`cmd_silent`).
#[inline]
pub fn set_cmd_silent(value: bool) {
    CMD_SILENT.store(value, Ordering::Relaxed);
}

/// Whether the full screen is active (`full_screen`).
#[inline]
pub fn full_screen() -> bool {
    FULL_SCREEN.load(Ordering::Relaxed)
}

/// Set whether the full screen is active (`full_screen`).
#[inline]
pub fn set_full_screen(value: bool) {
    FULL_SCREEN.store(value, Ordering::Relaxed);
}

/// Whether `'smartcase'` is temporarily disabled (`no_smartcase`).
#[inline]
pub fn no_smartcase() -> bool {
    NO_SMARTCASE.load(Ordering::Relaxed)
}

/// Set whether `'smartcase'` is temporarily disabled (`no_smartcase`).
#[inline]
pub fn set_no_smartcase(value: bool) {
    NO_SMARTCASE.store(value, Ordering::Relaxed);
}

/// Virtual column of `$` in `cpo` `$` mode (`dollar_vcol`, default `-1`).
#[inline]
pub fn dollar_vcol() -> i32 {
    DOLLAR_VCOL.load(Ordering::Relaxed)
}

/// Set virtual column of `$` (`dollar_vcol`).
#[inline]
pub fn set_dollar_vcol(value: i32) {
    DOLLAR_VCOL.store(value, Ordering::Relaxed);
}

/// Whether running in `--embed` mode (`embedded_mode`).
#[inline]
pub fn embedded_mode() -> bool {
    EMBEDDED_MODE.load(Ordering::Relaxed)
}

/// Set whether running in `--embed` mode (`embedded_mode`).
#[inline]
pub fn set_embedded_mode(value: bool) {
    EMBEDDED_MODE.store(value, Ordering::Relaxed);
}

/// Whether an error message is currently on display (`emsg_on_display`).
#[inline]
pub fn emsg_on_display() -> bool {
    EMSG_ON_DISPLAY.load(Ordering::Relaxed)
}

/// Set whether an error message is currently on display (`emsg_on_display`).
#[inline]
pub fn set_emsg_on_display(value: bool) {
    EMSG_ON_DISPLAY.store(value, Ordering::Relaxed);
}

/// Ex command nesting depth (`ex_nesting_level`).
#[inline]
pub fn ex_nesting_level() -> i32 {
    EX_NESTING_LEVEL.load(Ordering::Relaxed)
}

/// Increment/decrement `ex_nesting_level` by `delta`.
#[inline]
pub fn add_ex_nesting_level(delta: i32) {
    EX_NESTING_LEVEL.fetch_add(delta, Ordering::Relaxed);
}

/// Whether running in `--headless` mode (`headless_mode`).
#[inline]
pub fn headless_mode() -> bool {
    HEADLESS_MODE.load(Ordering::Relaxed)
}

/// Set whether running in `--headless` mode (`headless_mode`).
#[inline]
pub fn set_headless_mode(value: bool) {
    HEADLESS_MODE.store(value, Ordering::Relaxed);
}

/// Whether Insert mode started at end of line (`ins_at_eol`).
#[inline]
pub fn ins_at_eol() -> bool {
    INS_AT_EOL.load(Ordering::Relaxed)
}

/// Set whether Insert mode started at end of line (`ins_at_eol`).
#[inline]
pub fn set_ins_at_eol(value: bool) {
    INS_AT_EOL.store(value, Ordering::Relaxed);
}

/// Whether any message was output (`msg_didany`).
#[inline]
pub fn msg_didany() -> bool {
    MSG_DIDANY.load(Ordering::Relaxed)
}

/// Set whether any message was output (`msg_didany`).
#[inline]
pub fn set_msg_didany(value: bool) {
    MSG_DIDANY.store(value, Ordering::Relaxed);
}

/// Whether a message was output on the current line (`msg_didout`).
#[inline]
pub fn msg_didout() -> bool {
    MSG_DIDOUT.load(Ordering::Relaxed)
}

/// Set whether a message was output on the current line (`msg_didout`).
#[inline]
pub fn set_msg_didout(value: bool) {
    MSG_DIDOUT.store(value, Ordering::Relaxed);
}

/// Whether ext_messages should skip flushing (`msg_ext_skip_flush`).
#[inline]
pub fn msg_ext_skip_flush() -> bool {
    MSG_EXT_SKIP_FLUSH.load(Ordering::Relaxed)
}

/// Set whether ext_messages should skip flushing (`msg_ext_skip_flush`).
#[inline]
pub fn set_msg_ext_skip_flush(value: bool) {
    MSG_EXT_SKIP_FLUSH.store(value, Ordering::Relaxed);
}

/// Normal-mode stack pointer (`normal_sp`, default `-1`).
#[inline]
pub fn normal_sp() -> i32 {
    NORMAL_SP.load(Ordering::Relaxed)
}

/// Set normal-mode stack pointer (`normal_sp`).
#[inline]
pub fn set_normal_sp(value: i32) {
    NORMAL_SP.store(value, Ordering::Relaxed);
}

/// Increment/decrement `normal_sp` by `delta`.
#[inline]
pub fn add_normal_sp(delta: i32) {
    NORMAL_SP.fetch_add(delta, Ordering::Relaxed);
}

/// Previous line indent for Insert mode (`old_indent`).
#[inline]
pub fn old_indent() -> i32 {
    OLD_INDENT.load(Ordering::Relaxed)
}

/// Set previous line indent for Insert mode (`old_indent`).
#[inline]
pub fn set_old_indent(value: i32) {
    OLD_INDENT.store(value, Ordering::Relaxed);
}

/// Replace-mode undo offset (`replace_offset`).
#[inline]
pub fn replace_offset() -> i32 {
    REPLACE_OFFSET.load(Ordering::Relaxed)
}

/// Set replace-mode undo offset (`replace_offset`).
#[inline]
pub fn set_replace_offset(value: i32) {
    REPLACE_OFFSET.store(value, Ordering::Relaxed);
}

/// Increment/decrement `replace_offset` by `delta`.
#[inline]
pub fn add_replace_offset(delta: i32) {
    REPLACE_OFFSET.fetch_add(delta, Ordering::Relaxed);
}

/// Whether stdin is a TTY (`stdin_isatty`, default `true`).
#[inline]
pub fn stdin_isatty() -> bool {
    STDIN_ISATTY.load(Ordering::Relaxed)
}

/// Set whether stdin is a TTY (`stdin_isatty`).
#[inline]
pub fn set_stdin_isatty(value: bool) {
    STDIN_ISATTY.store(value, Ordering::Relaxed);
}

/// Whether Visual mode should be reselected (`VIsual_reselect`).
#[inline]
pub fn visual_reselect() -> i32 {
    VISUAL_RESELECT.load(Ordering::Relaxed)
}

/// Set whether Visual mode should be reselected (`VIsual_reselect`).
#[inline]
pub fn set_visual_reselect(value: i32) {
    VISUAL_RESELECT.store(value, Ordering::Relaxed);
}

/// Nesting count suppressing `BufEnter`/`WinEnter` autocmds (`autocmd_no_enter`).
#[inline]
pub fn autocmd_no_enter() -> i32 {
    AUTOCMD_NO_ENTER.load(Ordering::Relaxed)
}

/// Increment/decrement `autocmd_no_enter` by `delta`.
#[inline]
pub fn add_autocmd_no_enter(delta: i32) {
    AUTOCMD_NO_ENTER.fetch_add(delta, Ordering::Relaxed);
}

/// Nesting count suppressing `BufLeave`/`WinLeave` autocmds (`autocmd_no_leave`).
#[inline]
pub fn autocmd_no_leave() -> i32 {
    AUTOCMD_NO_LEAVE.load(Ordering::Relaxed)
}

/// Increment/decrement `autocmd_no_leave` by `delta`.
#[inline]
pub fn add_autocmd_no_leave(delta: i32) {
    AUTOCMD_NO_LEAVE.fetch_add(delta, Ordering::Relaxed);
}

/// Whether the Vimscript debugger prompt is active (`debug_mode`).
#[inline]
pub fn debug_mode() -> bool {
    DEBUG_MODE.load(Ordering::Relaxed)
}

/// Set whether the Vimscript debugger prompt is active (`debug_mode`).
#[inline]
pub fn set_debug_mode(value: bool) {
    DEBUG_MODE.store(value, Ordering::Relaxed);
}

/// Whether `:endif` was just executed (`did_endif`).
#[inline]
pub fn did_endif() -> bool {
    DID_ENDIF.load(Ordering::Relaxed)
}

/// Set whether `:endif` was just executed (`did_endif`).
#[inline]
pub fn set_did_endif(value: bool) {
    DID_ENDIF.store(value, Ordering::Relaxed);
}

/// Nesting lock during `<expr>` mapping evaluation (`expr_map_lock`).
#[inline]
pub fn expr_map_lock() -> i32 {
    crate::globals_retired::expr_map_lock.load(Ordering::Relaxed)
}

/// Set nesting lock during `<expr>` mapping evaluation (`expr_map_lock`).
#[inline]
pub fn set_expr_map_lock(value: i32) {
    crate::globals_retired::expr_map_lock.store(value, Ordering::Relaxed);
}

/// Increment/decrement `expr_map_lock` by `delta`.
#[inline]
pub fn add_expr_map_lock(delta: i32) {
    crate::globals_retired::expr_map_lock.fetch_add(delta, Ordering::Relaxed);
}

/// Preview-window height for `:ptag` (`g_do_tagpreview`).
#[inline]
pub fn g_do_tagpreview() -> i32 {
    G_DO_TAGPREVIEW.load(Ordering::Relaxed)
}

/// Set preview-window height for `:ptag` (`g_do_tagpreview`).
#[inline]
pub fn set_g_do_tagpreview(value: i32) {
    G_DO_TAGPREVIEW.store(value, Ordering::Relaxed);
}

/// Whether to ignore `-s` script input (`ignore_script`).
#[inline]
pub fn ignore_script() -> bool {
    IGNORE_SCRIPT.load(Ordering::Relaxed)
}

/// Set whether to ignore `-s` script input (`ignore_script`).
#[inline]
pub fn set_ignore_script(value: bool) {
    IGNORE_SCRIPT.store(value, Ordering::Relaxed);
}

/// Whether `:bufdo`/`:windo`/`:argdo`/`:tabdo` is running (`listcmd_busy`).
#[inline]
pub fn listcmd_busy() -> bool {
    LISTCMD_BUSY.load(Ordering::Relaxed)
}

/// Set whether `:bufdo`/`:windo`/`:argdo`/`:tabdo` is running (`listcmd_busy`).
#[inline]
pub fn set_listcmd_busy(value: bool) {
    LISTCMD_BUSY.store(value, Ordering::Relaxed);
}

/// Operator count prefix (`opcount`).
#[inline]
pub fn opcount() -> i32 {
    OPCOUNT.load(Ordering::Relaxed)
}

/// Set operator count prefix (`opcount`).
#[inline]
pub fn set_opcount(value: i32) {
    OPCOUNT.store(value, Ordering::Relaxed);
}

/// Register currently being executed via `@` (`reg_executing`, 0 when inactive).
#[inline]
pub fn reg_executing() -> i32 {
    REG_EXECUTING.load(Ordering::Relaxed)
}

/// Set register currently being executed (`reg_executing`).
#[inline]
pub fn set_reg_executing(value: i32) {
    REG_EXECUTING.store(value, Ordering::Relaxed);
}

/// Whether `update_topline` should be skipped (`skip_update_topline`).
#[inline]
pub fn skip_update_topline() -> bool {
    SKIP_UPDATE_TOPLINE.load(Ordering::Relaxed)
}

/// Set whether `update_topline` should be skipped (`skip_update_topline`).
#[inline]
pub fn set_skip_update_topline(value: bool) {
    SKIP_UPDATE_TOPLINE.store(value, Ordering::Relaxed);
}

/// Statusline syntax highlight state (`stl_syntax`).
#[inline]
pub fn stl_syntax() -> i32 {
    STL_SYNTAX.load(Ordering::Relaxed)
}

/// Set statusline syntax highlight state (`stl_syntax`).
#[inline]
pub fn set_stl_syntax(value: i32) {
    STL_SYNTAX.store(value, Ordering::Relaxed);
}

/// Nesting count of `vgetc()` calls (`vgetc_busy`).
#[inline]
pub fn vgetc_busy() -> i32 {
    VGETC_BUSY.load(Ordering::Relaxed)
}

/// Set nesting count of `vgetc()` calls (`vgetc_busy`).
#[inline]
pub fn set_vgetc_busy(value: i32) {
    VGETC_BUSY.store(value, Ordering::Relaxed);
}

/// Increment/decrement `vgetc_busy` by `delta`.
#[inline]
pub fn add_vgetc_busy(delta: i32) {
    VGETC_BUSY.fetch_add(delta, Ordering::Relaxed);
}

/// Whether the command line was the last thing drawn (`cmdline_was_last_drawn`).
#[inline]
pub fn cmdline_was_last_drawn() -> bool {
    CMDLINE_WAS_LAST_DRAWN.load(Ordering::Relaxed)
}

/// Set whether the command line was the last thing drawn (`cmdline_was_last_drawn`).
#[inline]
pub fn set_cmdline_was_last_drawn(value: bool) {
    CMDLINE_WAS_LAST_DRAWN.store(value, Ordering::Relaxed);
}

/// Characters escaped with a backslash when a file name is inserted on the
/// command line (`escape_chars`, `" \t\\\"|"`).
pub const ESCAPE_CHARS: &core::ffi::CStr = c" \t\\\"|";

/// UI extension names (`ui_ext_names[]`) in `UIExtension` order; the first
/// five are the global widgets a Lua `vim.ui_attach()` may request.
pub const UI_EXT_NAMES: [&core::ffi::CStr; 10] = [
    c"ext_cmdline",
    c"ext_popupmenu",
    c"ext_tabline",
    c"ext_wildmenu",
    c"ext_messages",
    c"ext_linegrid",
    c"ext_multigrid",
    c"ext_hlstate",
    c"ext_termcolors",
    c"_debug_float",
];

/// Build-time fall-back for `$VIM` (`default_vim_dir`); shown by `:version`.
pub const DEFAULT_VIM_DIR: &core::ffi::CStr = c"/usr/local/share/nvim";

/// Build-time fall-back for `$VIMRUNTIME` (`default_vimruntime_dir`); empty
/// means "derive it from [`DEFAULT_VIM_DIR`]".
pub const DEFAULT_VIMRUNTIME_DIR: &core::ffi::CStr = c"";

/// Build-time library directory (`default_lib_dir`), tried before the
/// executable-relative `lib/nvim`.
pub const DEFAULT_LIB_DIR: &core::ffi::CStr = c"/usr/local/lib/nvim";

/// Whether `$VIM` was set by Nvim (`didset_vim`).
#[inline]
pub fn didset_vim() -> bool {
    DIDSET_VIM.load(Ordering::Relaxed)
}

/// Set whether `$VIM` was set by Nvim (`didset_vim`).
#[inline]
pub fn set_didset_vim(value: bool) {
    DIDSET_VIM.store(value, Ordering::Relaxed);
}

/// Whether `$VIMRUNTIME` was set by Nvim (`didset_vimruntime`).
#[inline]
pub fn didset_vimruntime() -> bool {
    DIDSET_VIMRUNTIME.load(Ordering::Relaxed)
}

/// Set whether `$VIMRUNTIME` was set by Nvim (`didset_vimruntime`).
#[inline]
pub fn set_didset_vimruntime(value: bool) {
    DIDSET_VIMRUNTIME.store(value, Ordering::Relaxed);
}

/// Number of context lines for diff mode (`diff_context`, default `6`).
#[inline]
pub fn diff_context() -> i32 {
    DIFF_CONTEXT.load(Ordering::Relaxed)
}

/// Set number of context lines for diff mode (`diff_context`).
#[inline]
pub fn set_diff_context(value: i32) {
    DIFF_CONTEXT.store(value, Ordering::Relaxed);
}

/// Whether Ex mode should suppress reprinting the current line (`ex_no_reprint`).
#[inline]
pub fn ex_no_reprint() -> bool {
    EX_NO_REPRINT.load(Ordering::Relaxed)
}

/// Set whether Ex mode should suppress reprinting (`ex_no_reprint`).
#[inline]
pub fn set_ex_no_reprint(value: bool) {
    EX_NO_REPRINT.store(value, Ordering::Relaxed);
}

/// Whether the current message is informational (`info_message`).
#[inline]
pub fn info_message() -> bool {
    INFO_MESSAGE.load(Ordering::Relaxed)
}

/// Set whether the current message is informational (`info_message`).
#[inline]
pub fn set_info_message(value: bool) {
    INFO_MESSAGE.store(value, Ordering::Relaxed);
}

/// Whether Vimscript garbage collection may run (`may_garbage_collect`).
#[inline]
pub fn may_garbage_collect() -> bool {
    MAY_GARBAGE_COLLECT.load(Ordering::Relaxed)
}

/// Set whether Vimscript garbage collection may run (`may_garbage_collect`).
#[inline]
pub fn set_may_garbage_collect(value: bool) {
    MAY_GARBAGE_COLLECT.store(value, Ordering::Relaxed);
}

/// Whether `fileinfo()` should be printed after redraw (`need_fileinfo`).
#[inline]
pub fn need_fileinfo() -> bool {
    NEED_FILEINFO.load(Ordering::Relaxed)
}

/// Set whether `fileinfo()` should be printed (`need_fileinfo`).
#[inline]
pub fn set_need_fileinfo(value: bool) {
    NEED_FILEINFO.store(value, Ordering::Relaxed);
}

/// Whether abbreviations are disabled (`no_abbr`, default `true`).
#[inline]
pub fn no_abbr() -> bool {
    NO_ABBR.load(Ordering::Relaxed)
}

/// Set whether abbreviations are disabled (`no_abbr`).
#[inline]
pub fn set_no_abbr(value: bool) {
    NO_ABBR.store(value, Ordering::Relaxed);
}

/// Nesting count disabling `0` mapping (`no_zero_mapping`).
#[inline]
pub fn no_zero_mapping() -> i32 {
    NO_ZERO_MAPPING.load(Ordering::Relaxed)
}

/// Increment/decrement `no_zero_mapping` by `delta`.
#[inline]
pub fn add_no_zero_mapping(delta: i32) {
    NO_ZERO_MAPPING.fetch_add(delta, Ordering::Relaxed);
}

/// Whether started in read-only mode (`-R`, `readonlymode`).
#[inline]
pub fn readonlymode() -> bool {
    READONLYMODE.load(Ordering::Relaxed)
}

/// Set whether started in read-only mode (`readonlymode`).
#[inline]
pub fn set_readonlymode(value: bool) {
    READONLYMODE.store(value, Ordering::Relaxed);
}

/// Screen column where `'showcmd'` starts (`sc_col`).
#[inline]
pub fn sc_col() -> i32 {
    crate::globals_retired::sc_col.load(Ordering::Relaxed)
}

/// Set screen column where `'showcmd'` starts (`sc_col`).
#[inline]
pub fn set_sc_col(value: i32) {
    crate::globals_retired::sc_col.store(value, Ordering::Relaxed);
}

/// Whether stdout is a TTY (`stdout_isatty`, default `true`).
#[inline]
pub fn stdout_isatty() -> bool {
    STDOUT_ISATTY.load(Ordering::Relaxed)
}

/// Set whether stdout is a TTY (`stdout_isatty`).
#[inline]
pub fn set_stdout_isatty(value: bool) {
    STDOUT_ISATTY.store(value, Ordering::Relaxed);
}

/// Whether user chose Quit at the swap-exists prompt (`swap_exists_did_quit`).
#[inline]
pub fn swap_exists_did_quit() -> bool {
    SWAP_EXISTS_DID_QUIT.load(Ordering::Relaxed)
}

/// Set whether user chose Quit at the swap-exists prompt (`swap_exists_did_quit`).
#[inline]
pub fn set_swap_exists_did_quit(value: bool) {
    SWAP_EXISTS_DID_QUIT.store(value, Ordering::Relaxed);
}

/// Whether `-` (read from stdin) was used on startup (`used_stdin`).
#[inline]
pub fn used_stdin() -> bool {
    USED_STDIN.load(Ordering::Relaxed)
}

/// Set whether `-` (read from stdin) was used on startup (`used_stdin`).
#[inline]
pub fn set_used_stdin(value: bool) {
    USED_STDIN.store(value, Ordering::Relaxed);
}

/// Buffer number currently being processed by an autocmd (`autocmd_bufnr`).
#[inline]
pub fn autocmd_bufnr() -> i32 {
    AUTOCMD_BUFNR.load(Ordering::Relaxed)
}

/// Set buffer number currently being processed by an autocmd (`autocmd_bufnr`).
#[inline]
pub fn set_autocmd_bufnr(value: i32) {
    AUTOCMD_BUFNR.store(value, Ordering::Relaxed);
}

/// Debugger break nesting level (`debug_break_level`, default `-1`).
#[inline]
pub fn debug_break_level() -> i32 {
    DEBUG_BREAK_LEVEL.load(Ordering::Relaxed)
}

/// Set debugger break nesting level (`debug_break_level`).
#[inline]
pub fn set_debug_break_level(value: i32) {
    DEBUG_BREAK_LEVEL.store(value, Ordering::Relaxed);
    update_lines_watched();
}

/// Whether error messages should not be redirected (`emsg_noredir`).
#[inline]
pub fn emsg_noredir() -> bool {
    EMSG_NOREDIR.load(Ordering::Relaxed)
}

/// Set whether error messages should not be redirected (`emsg_noredir`).
#[inline]
pub fn set_emsg_noredir(value: bool) {
    EMSG_NOREDIR.store(value, Ordering::Relaxed);
}

/// Whether the next error message is severe (`emsg_severe`).
#[inline]
pub fn emsg_severe() -> i32 {
    EMSG_SEVERE.load(Ordering::Relaxed)
}

/// Set whether the next error message is severe (`emsg_severe`).
#[inline]
pub fn set_emsg_severe(value: i32) {
    EMSG_SEVERE.store(value, Ordering::Relaxed);
}

/// Nesting count for skipping error messages (`emsg_skip`).
#[inline]
pub fn emsg_skip() -> i32 {
    EMSG_SKIP.load(Ordering::Relaxed)
}

/// Set nesting count for skipping error messages (`emsg_skip`).
#[inline]
pub fn set_emsg_skip(value: i32) {
    EMSG_SKIP.store(value, Ordering::Relaxed);
}

/// Adjust `emsg_skip` by `delta`.
#[inline]
pub fn add_emsg_skip(delta: i32) {
    EMSG_SKIP.fetch_add(delta, Ordering::Relaxed);
}

/// Whether CTRL-C is mapped in the current mode (`mapped_ctrl_c`).
#[inline]
pub fn mapped_ctrl_c() -> i32 {
    MAPPED_CTRL_C.load(Ordering::Relaxed)
}

/// Set whether CTRL-C is mapped in the current mode (`mapped_ctrl_c`).
#[inline]
pub fn set_mapped_ctrl_c(value: i32) {
    MAPPED_CTRL_C.store(value, Ordering::Relaxed);
}

/// Whether message history recording is temporarily disabled (`msg_hist_off`).
#[inline]
pub fn msg_hist_off() -> bool {
    MSG_HIST_OFF.load(Ordering::Relaxed)
}

/// Set whether message history recording is temporarily disabled (`msg_hist_off`).
#[inline]
pub fn set_msg_hist_off(value: bool) {
    MSG_HIST_OFF.store(value, Ordering::Relaxed);
}

/// Whether `:bufdo`/`:argdo`/etc. should overwrite the previous message (`msg_listdo_overwrite`).
#[inline]
pub fn msg_listdo_overwrite() -> i32 {
    MSG_LISTDO_OVERWRITE.load(Ordering::Relaxed)
}

/// Set `msg_listdo_overwrite`.
#[inline]
pub fn set_msg_listdo_overwrite(value: i32) {
    MSG_LISTDO_OVERWRITE.store(value, Ordering::Relaxed);
}

/// Whether file timestamps need checking (`need_check_timestamps`).
#[inline]
pub fn need_check_timestamps() -> bool {
    NEED_CHECK_TIMESTAMPS.load(Ordering::Relaxed)
}

/// Set whether file timestamps need checking (`need_check_timestamps`).
#[inline]
pub fn set_need_check_timestamps(value: bool) {
    NEED_CHECK_TIMESTAMPS.store(value, Ordering::Relaxed);
}

/// Whether highlight groups changed and need notification (`need_highlight_changed`, default `true`).
#[inline]
pub fn need_highlight_changed() -> bool {
    NEED_HIGHLIGHT_CHANGED.load(Ordering::Relaxed)
}

/// Set `need_highlight_changed`.
#[inline]
pub fn set_need_highlight_changed(value: bool) {
    NEED_HIGHLIGHT_CHANGED.store(value, Ordering::Relaxed);
}

/// Whether to restart Visual/Select mode after Insert (`restart_VIsual_select`).
#[inline]
pub fn restart_visual_select() -> i32 {
    RESTART_VISUAL_SELECT.load(Ordering::Relaxed)
}

/// Set `restart_VIsual_select`.
#[inline]
pub fn set_restart_visual_select(value: i32) {
    RESTART_VISUAL_SELECT.store(value, Ordering::Relaxed);
}

/// First line for search highlighting (`search_first_line`).
#[inline]
pub fn search_first_line() -> i32 {
    SEARCH_FIRST_LINE.load(Ordering::Relaxed)
}

/// Set `search_first_line`.
#[inline]
pub fn set_search_first_line(value: i32) {
    SEARCH_FIRST_LINE.store(value, Ordering::Relaxed);
}

/// Error exit code for UI client (`ui_client_error_exit`, default `-1`).
#[inline]
pub fn ui_client_error_exit() -> i32 {
    UI_CLIENT_ERROR_EXIT.load(Ordering::Relaxed)
}

/// Set `ui_client_error_exit`.
#[inline]
pub fn set_ui_client_error_exit(value: i32) {
    UI_CLIENT_ERROR_EXIT.store(value, Ordering::Relaxed);
}

/// Exit status for UI client (`ui_client_exit_status`).
#[inline]
pub fn ui_client_exit_status() -> i32 {
    UI_CLIENT_EXIT_STATUS.load(Ordering::Relaxed)
}

/// Set `ui_client_exit_status`.
#[inline]
pub fn set_ui_client_exit_status(value: i32) {
    UI_CLIENT_EXIT_STATUS.store(value, Ordering::Relaxed);
}

/// `v:dying` level (`v_dying`).
#[inline]
pub fn v_dying() -> i32 {
    V_DYING.load(Ordering::Relaxed)
}

/// Set `v:dying` level (`v_dying`).
#[inline]
pub fn set_v_dying(value: i32) {
    V_DYING.store(value, Ordering::Relaxed);
}

/// Last character read by `vgetc()` (`vgetc_char`).
#[inline]
pub fn vgetc_char() -> i32 {
    VGETC_CHAR.load(Ordering::Relaxed)
}

/// Set `vgetc_char`.
#[inline]
pub fn set_vgetc_char(value: i32) {
    VGETC_CHAR.store(value, Ordering::Relaxed);
}

/// Modifier mask for the last character read by `vgetc()` (`vgetc_mod_mask`).
#[inline]
pub fn vgetc_mod_mask() -> i32 {
    VGETC_MOD_MASK.load(Ordering::Relaxed)
}

/// Set `vgetc_mod_mask`.
#[inline]
pub fn set_vgetc_mod_mask(value: i32) {
    VGETC_MOD_MASK.store(value, Ordering::Relaxed);
}

/// Whether garbage collection has been requested (`want_garbage_collect`).
#[inline]
pub fn want_garbage_collect() -> bool {
    WANT_GARBAGE_COLLECT.load(Ordering::Relaxed)
}

/// Set `want_garbage_collect`.
#[inline]
pub fn set_want_garbage_collect(value: bool) {
    WANT_GARBAGE_COLLECT.store(value, Ordering::Relaxed);
}

/// Whether the last argument in the arglist has been edited (`arg_had_last`).
#[inline]
pub fn arg_had_last() -> bool {
    ARG_HAD_LAST.load(Ordering::Relaxed)
}

/// Set `arg_had_last`.
#[inline]
pub fn set_arg_had_last(value: bool) {
    ARG_HAD_LAST.store(value, Ordering::Relaxed);
}

/// Whether `autocmd_fname` is already a full path (`autocmd_fname_full`).
#[inline]
pub fn autocmd_fname_full() -> i32 {
    AUTOCMD_FNAME_FULL.load(Ordering::Relaxed)
}

/// Set `autocmd_fname_full`.
#[inline]
pub fn set_autocmd_fname_full(value: i32) {
    AUTOCMD_FNAME_FULL.store(value, Ordering::Relaxed);
}

/// Whether `vim_beep()` was called (`called_vim_beep`).
#[inline]
pub fn called_vim_beep() -> bool {
    CALLED_VIM_BEEP.load(Ordering::Relaxed)
}

/// Set `called_vim_beep`.
#[inline]
pub fn set_called_vim_beep(value: bool) {
    CALLED_VIM_BEEP.store(value, Ordering::Relaxed);
}

/// Normal background color for cterm (`cterm_normal_bg_color`).
#[inline]
pub fn cterm_normal_bg_color() -> i32 {
    CTERM_NORMAL_BG_COLOR.load(Ordering::Relaxed)
}

/// Set `cterm_normal_bg_color`.
#[inline]
pub fn set_cterm_normal_bg_color(value: i32) {
    CTERM_NORMAL_BG_COLOR.store(value, Ordering::Relaxed);
}

/// Normal foreground color for cterm (`cterm_normal_fg_color`).
#[inline]
pub fn cterm_normal_fg_color() -> i32 {
    CTERM_NORMAL_FG_COLOR.load(Ordering::Relaxed)
}

/// Set `cterm_normal_fg_color`.
#[inline]
pub fn set_cterm_normal_fg_color(value: i32) {
    CTERM_NORMAL_FG_COLOR.store(value, Ordering::Relaxed);
}

/// Whether debugger already printed a message (`debug_did_msg`).
#[inline]
pub fn debug_did_msg() -> i32 {
    DEBUG_DID_MSG.load(Ordering::Relaxed)
}

/// Set `debug_did_msg`.
#[inline]
pub fn set_debug_did_msg(value: i32) {
    DEBUG_DID_MSG.store(value, Ordering::Relaxed);
}

/// Whether out-of-memory message has been shown (`did_outofmem_msg`).
#[inline]
pub fn did_outofmem_msg() -> bool {
    DID_OUTOFMEM_MSG.load(Ordering::Relaxed)
}

/// Set `did_outofmem_msg`.
#[inline]
pub fn set_did_outofmem_msg(value: bool) {
    DID_OUTOFMEM_MSG.store(value, Ordering::Relaxed);
}

/// Whether `:syncbind` was executed (`did_syncbind`).
#[inline]
pub fn did_syncbind() -> bool {
    DID_SYNCBIND.load(Ordering::Relaxed)
}

/// Set `did_syncbind`.
#[inline]
pub fn set_did_syncbind(value: bool) {
    DID_SYNCBIND.store(value, Ordering::Relaxed);
}

/// Foldcolumn width for diff mode (`diff_foldcolumn`, default `2`).
#[inline]
pub fn diff_foldcolumn() -> i32 {
    DIFF_FOLDCOLUMN.load(Ordering::Relaxed)
}

/// Set `diff_foldcolumn`.
#[inline]
pub fn set_diff_foldcolumn(value: i32) {
    DIFF_FOLDCOLUMN.store(value, Ordering::Relaxed);
}

/// Whether diff mode needs scrollbind update (`diff_need_scrollbind`).
#[inline]
pub fn diff_need_scrollbind() -> bool {
    DIFF_NEED_SCROLLBIND.load(Ordering::Relaxed)
}

/// Set `diff_need_scrollbind`.
#[inline]
pub fn set_diff_need_scrollbind(value: bool) {
    DIFF_NEED_SCROLLBIND.store(value, Ordering::Relaxed);
}

/// Exit value for Ex mode (`ex_exitval`).
#[inline]
pub fn ex_exitval() -> i32 {
    EX_EXITVAL.load(Ordering::Relaxed)
}

/// Set `ex_exitval`.
#[inline]
pub fn set_ex_exitval(value: i32) {
    EX_EXITVAL.store(value, Ordering::Relaxed);
}

/// Force restarting Insert mode (`force_restart_edit`).
#[inline]
pub fn force_restart_edit() -> i32 {
    FORCE_RESTART_EDIT.load(Ordering::Relaxed)
}

/// Set `force_restart_edit`.
#[inline]
pub fn set_force_restart_edit(value: i32) {
    FORCE_RESTART_EDIT.store(value, Ordering::Relaxed);
}

/// Minimum log level (`g_min_log_level`, default `3`).
#[inline]
pub fn g_min_log_level() -> i32 {
    G_MIN_LOG_LEVEL.load(Ordering::Relaxed)
}

/// Set `g_min_log_level`.
#[inline]
pub fn set_g_min_log_level(value: i32) {
    G_MIN_LOG_LEVEL.store(value, Ordering::Relaxed);
}

/// Whether tag jump originated at cursor (`g_tag_at_cursor`).
#[inline]
pub fn g_tag_at_cursor() -> i32 {
    G_TAG_AT_CURSOR.load(Ordering::Relaxed)
}

/// Set `g_tag_at_cursor`.
#[inline]
pub fn set_g_tag_at_cursor(value: i32) {
    G_TAG_AT_CURSOR.store(value, Ordering::Relaxed);
}

/// Nesting count suppressing timestamp checks (`no_check_timestamps`).
#[inline]
pub fn no_check_timestamps() -> i32 {
    NO_CHECK_TIMESTAMPS.load(Ordering::Relaxed)
}

/// Set `no_check_timestamps`.
#[inline]
pub fn set_no_check_timestamps(value: i32) {
    NO_CHECK_TIMESTAMPS.store(value, Ordering::Relaxed);
}

/// Pending register name to end executing (`pending_end_reg_executing`).
#[inline]
pub fn pending_end_reg_executing() -> i32 {
    PENDING_END_REG_EXECUTING.load(Ordering::Relaxed)
}

/// Set `pending_end_reg_executing`.
#[inline]
pub fn set_pending_end_reg_executing(value: i32) {
    PENDING_END_REG_EXECUTING.store(value, Ordering::Relaxed);
}

/// The `@` register execution state: the register being executed and whether its end is
/// pending. Saved and restored as one value so no caller can put back half of it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RegExecState {
    register: i32,
    pending_end: i32,
}

/// Snapshot of `reg_executing` and `pending_end_reg_executing`.
#[inline]
pub fn reg_exec_state() -> RegExecState {
    RegExecState {
        register: reg_executing(),
        pending_end: pending_end_reg_executing(),
    }
}

/// Put back a snapshot taken by [`reg_exec_state`].
#[inline]
pub fn restore_reg_exec_state(state: RegExecState) {
    set_reg_executing(state.register);
    set_pending_end_reg_executing(state.pending_end);
}

/// Tabpage number for postponed split (`postponed_split_tab`).
#[inline]
pub fn postponed_split_tab() -> i32 {
    POSTPONED_SPLIT_TAB.load(Ordering::Relaxed)
}

/// Set `postponed_split_tab`.
#[inline]
pub fn set_postponed_split_tab(value: i32) {
    POSTPONED_SPLIT_TAB.store(value, Ordering::Relaxed);
}

/// Register name for `:redir` (`redir_reg`).
#[inline]
pub fn redir_reg() -> i32 {
    REDIR_REG.load(Ordering::Relaxed)
}

/// Set `redir_reg`.
#[inline]
pub fn set_redir_reg(value: i32) {
    REDIR_REG.store(value, Ordering::Relaxed);
}

/// Exclusive selection adjustment in Select mode (`VIsual_select_exclu_adj`).
#[inline]
pub fn visual_select_exclu_adj() -> i32 {
    VISUAL_SELECT_EXCLU_ADJ.load(Ordering::Relaxed)
}

/// Set `VIsual_select_exclu_adj`.
#[inline]
pub fn set_visual_select_exclu_adj(value: i32) {
    VISUAL_SELECT_EXCLU_ADJ.store(value, Ordering::Relaxed);
}

/// Register name for Select mode paste (`VIsual_select_reg`).
#[inline]
pub fn visual_select_reg() -> i32 {
    VISUAL_SELECT_REG.load(Ordering::Relaxed)
}

/// Set `VIsual_select_reg`.
#[inline]
pub fn set_visual_select_reg(value: i32) {
    VISUAL_SELECT_REG.store(value, Ordering::Relaxed);
}

/// Highlight attribute for Insert-mode submode (`edit_submode_highl`).
#[inline]
pub fn edit_submode_highl() -> i32 {
    EDIT_SUBMODE_HIGHL.load(Ordering::Relaxed)
}

/// Set `edit_submode_highl`.
#[inline]
pub fn set_edit_submode_highl(value: i32) {
    EDIT_SUBMODE_HIGHL.store(value, Ordering::Relaxed);
}

/// Include-link highlight flag (`include_link`).
#[inline]
pub fn include_link() -> i32 {
    INCLUDE_LINK.load(Ordering::Relaxed)
}

/// Set `include_link`.
#[inline]
pub fn set_include_link(value: i32) {
    INCLUDE_LINK.store(value, Ordering::Relaxed);
}

/// Include-none highlight flag (`include_none`).
#[inline]
pub fn include_none() -> i32 {
    INCLUDE_NONE.load(Ordering::Relaxed)
}

/// Set `include_none`.
#[inline]
pub fn set_include_none(value: i32) {
    INCLUDE_NONE.store(value, Ordering::Relaxed);
}

/// Whether to keep `bt=help` flag when loading a buffer (`keep_help_flag`).
#[inline]
pub fn keep_help_flag() -> bool {
    KEEP_HELP_FLAG.load(Ordering::Relaxed)
}

/// Set `keep_help_flag`.
#[inline]
pub fn set_keep_help_flag(value: bool) {
    KEEP_HELP_FLAG.store(value, Ordering::Relaxed);
}

/// Mapping tick counter (`maptick`).
#[inline]
pub fn maptick() -> i32 {
    MAPTICK.load(Ordering::Relaxed)
}

/// Set `maptick`.
#[inline]
pub fn set_maptick(value: i32) {
    MAPTICK.store(value, Ordering::Relaxed);
}

/// Whether mouse click was past the bottom line (`mouse_past_bottom`).
#[inline]
pub fn mouse_past_bottom() -> bool {
    MOUSE_PAST_BOTTOM.load(Ordering::Relaxed)
}

/// Set `mouse_past_bottom`.
#[inline]
pub fn set_mouse_past_bottom(value: bool) {
    MOUSE_PAST_BOTTOM.store(value, Ordering::Relaxed);
}

/// Whether ext_messages skips verbose output (`msg_ext_skip_verbose`).
#[inline]
pub fn msg_ext_skip_verbose() -> bool {
    MSG_EXT_SKIP_VERBOSE.load(Ordering::Relaxed)
}

/// Set `msg_ext_skip_verbose`.
#[inline]
pub fn set_msg_ext_skip_verbose(value: bool) {
    MSG_EXT_SKIP_VERBOSE.store(value, Ordering::Relaxed);
}

/// Message grid scroll discount (`msg_grid_scroll_discount`).
#[inline]
pub fn msg_grid_scroll_discount() -> i32 {
    MSG_GRID_SCROLL_DISCOUNT.load(Ordering::Relaxed)
}

/// Set `msg_grid_scroll_discount`.
#[inline]
pub fn set_msg_grid_scroll_discount(value: i32) {
    MSG_GRID_SCROLL_DISCOUNT.store(value, Ordering::Relaxed);
}

/// `msg_scrolled` value recorded at last flush (`msg_scrolled_at_flush`).
#[inline]
pub fn msg_scrolled_at_flush() -> i32 {
    MSG_SCROLLED_AT_FLUSH.load(Ordering::Relaxed)
}

/// Set `msg_scrolled_at_flush`.
#[inline]
pub fn set_msg_scrolled_at_flush(value: i32) {
    MSG_SCROLLED_AT_FLUSH.store(value, Ordering::Relaxed);
}

/// Whether to ignore `msg_scrolled` (`msg_scrolled_ign`).
#[inline]
pub fn msg_scrolled_ign() -> bool {
    MSG_SCROLLED_IGN.load(Ordering::Relaxed)
}

/// Set `msg_scrolled_ign`.
#[inline]
pub fn set_msg_scrolled_ign(value: bool) {
    MSG_SCROLLED_IGN.store(value, Ordering::Relaxed);
}

/// Whether a pending exception needs to be rethrown (`need_rethrow`).
#[inline]
pub fn need_rethrow() -> bool {
    NEED_RETHROW.load(Ordering::Relaxed)
}

/// Set `need_rethrow`.
#[inline]
pub fn set_need_rethrow(value: bool) {
    NEED_RETHROW.store(value, Ordering::Relaxed);
}

/// Whether Ex mode activation is pending (`pending_exmode_active`).
#[inline]
pub fn pending_exmode_active() -> bool {
    PENDING_EXMODE_ACTIVE.load(Ordering::Relaxed)
}

/// Set `pending_exmode_active`.
#[inline]
pub fn set_pending_exmode_active(value: bool) {
    PENDING_EXMODE_ACTIVE.store(value, Ordering::Relaxed);
}

/// Whether `:redir` is redirecting to a variable (`redir_vname`).
#[inline]
pub fn redir_vname() -> i32 {
    REDIR_VNAME.load(Ordering::Relaxed)
}

/// Set `redir_vname`.
#[inline]
pub fn set_redir_vname(value: i32) {
    REDIR_VNAME.store(value, Ordering::Relaxed);
}

/// Whether redoing a Visual-mode command (`redo_VIsual_busy`).
#[inline]
pub fn redo_visual_busy() -> i32 {
    REDO_VISUAL_BUSY.load(Ordering::Relaxed)
}

/// Set `redo_VIsual_busy`.
#[inline]
pub fn set_redo_visual_busy(value: i32) {
    REDO_VISUAL_BUSY.store(value, Ordering::Relaxed);
}

/// Whether screen resize is currently in progress (`resizing_screen`).
#[inline]
pub fn resizing_screen() -> bool {
    RESIZING_SCREEN.load(Ordering::Relaxed)
}

/// Set `resizing_screen`.
#[inline]
pub fn set_resizing_screen(value: bool) {
    RESIZING_SCREEN.store(value, Ordering::Relaxed);
}

/// Length of the last search command (`searchcmdlen`).
#[inline]
pub fn searchcmdlen() -> i32 {
    SEARCHCMDLEN.load(Ordering::Relaxed)
}

/// Set `searchcmdlen`.
#[inline]
pub fn set_searchcmdlen(value: i32) {
    SEARCHCMDLEN.store(value, Ordering::Relaxed);
}

/// Whether to skip `win_fix_scroll` (`skip_win_fix_scroll`).
#[inline]
pub fn skip_win_fix_scroll() -> bool {
    SKIP_WIN_FIX_SCROLL.load(Ordering::Relaxed)
}

/// Set `skip_win_fix_scroll`.
#[inline]
pub fn set_skip_win_fix_scroll(value: bool) {
    SKIP_WIN_FIX_SCROLL.store(value, Ordering::Relaxed);
}

/// Whether typebuf was empty before reading (`typebuf_was_empty`).
#[inline]
pub fn typebuf_was_empty() -> i32 {
    TYPEBUF_WAS_EMPTY.load(Ordering::Relaxed)
}

/// Set `typebuf_was_empty`.
#[inline]
pub fn set_typebuf_was_empty(value: i32) {
    TYPEBUF_WAS_EMPTY.store(value, Ordering::Relaxed);
}

/// One-shot undo sync state (`u_sync_once`).
#[inline]
pub fn u_sync_once() -> i32 {
    U_SYNC_ONCE.load(Ordering::Relaxed)
}

/// Set `u_sync_once`.
#[inline]
pub fn set_u_sync_once(value: i32) {
    U_SYNC_ONCE.store(value, Ordering::Relaxed);
}

/// Whether a UI client is attached (`ui_client_attached`).
#[inline]
pub fn ui_client_attached() -> bool {
    UI_CLIENT_ATTACHED.load(Ordering::Relaxed)
}

/// Set `ui_client_attached`.
#[inline]
pub fn set_ui_client_attached(value: bool) {
    UI_CLIENT_ATTACHED.store(value, Ordering::Relaxed);
}

/// Whether CTRL-C interrupts (`ctrl_c_interrupts`, default `true`).
#[inline]
pub fn ctrl_c_interrupts() -> bool {
    CTRL_C_INTERRUPTS.load(Ordering::Relaxed)
}

/// Set `ctrl_c_interrupts`.
#[inline]
pub fn set_ctrl_c_interrupts(value: bool) {
    CTRL_C_INTERRUPTS.store(value, Ordering::Relaxed);
}

/// Whether a syntax error message was emitted (`did_emsg_syntax`).
#[inline]
pub fn did_emsg_syntax() -> bool {
    DID_EMSG_SYNTAX.load(Ordering::Relaxed)
}

/// Set `did_emsg_syntax`.
#[inline]
pub fn set_did_emsg_syntax(value: bool) {
    DID_EMSG_SYNTAX.store(value, Ordering::Relaxed);
}

static STARTUP_IS_TIMED: AtomicBool = AtomicBool::new(false);

/// Whether `--startuptime` is writing its report (`time_fd` is not null in C).
#[inline]
pub fn startup_is_timed() -> bool {
    STARTUP_IS_TIMED.load(Ordering::Relaxed)
}

/// Set when the report of `--startuptime` begins and ends.
#[inline]
pub fn set_startup_is_timed(value: bool) {
    STARTUP_IS_TIMED.store(value, Ordering::Relaxed);
}

/// Whether packages have been sourced (`did_source_packages`).
#[inline]
pub fn did_source_packages() -> bool {
    DID_SOURCE_PACKAGES.load(Ordering::Relaxed)
}

/// Set `did_source_packages`.
#[inline]
pub fn set_did_source_packages(value: bool) {
    DID_SOURCE_PACKAGES.store(value, Ordering::Relaxed);
}

/// Whether `wait_return()` was just called (`did_wait_return`).
#[inline]
pub fn did_wait_return() -> bool {
    DID_WAIT_RETURN.load(Ordering::Relaxed)
}

/// Set `did_wait_return`.
#[inline]
pub fn set_did_wait_return(value: bool) {
    DID_WAIT_RETURN.store(value, Ordering::Relaxed);
}

/// Highlight id for `keep_msg` (`keep_msg_hl_id`).
#[inline]
pub fn keep_msg_hl_id() -> i32 {
    KEEP_MSG_HL_ID.load(Ordering::Relaxed)
}

/// Set `keep_msg_hl_id`.
#[inline]
pub fn set_keep_msg_hl_id(value: i32) {
    KEEP_MSG_HL_ID.store(value, Ordering::Relaxed);
}

/// Highest arglist id allocated (`max_alist_id`).
#[inline]
pub fn max_alist_id() -> i32 {
    MAX_ALIST_ID.load(Ordering::Relaxed)
}

/// Set `max_alist_id`.
#[inline]
pub fn set_max_alist_id(value: i32) {
    MAX_ALIST_ID.store(value, Ordering::Relaxed);
}

/// Whether ext_messages should overwrite the previous message (`msg_ext_overwrite`).
#[inline]
pub fn msg_ext_overwrite() -> bool {
    MSG_EXT_OVERWRITE.load(Ordering::Relaxed)
}

/// Set `msg_ext_overwrite`.
#[inline]
pub fn set_msg_ext_overwrite(value: bool) {
    MSG_EXT_OVERWRITE.store(value, Ordering::Relaxed);
}

/// Global highlight namespace id (`ns_hl_global`).
#[inline]
pub fn ns_hl_global() -> i32 {
    NS_HL_GLOBAL.load(Ordering::Relaxed)
}

/// Set `ns_hl_global`.
#[inline]
pub fn set_ns_hl_global(value: i32) {
    NS_HL_GLOBAL.store(value, Ordering::Relaxed);
}

/// Highlight namespace currently applied to drawing (`ns_hl_active`; `-1` forces
/// the next `hl_check_ns()` to re-resolve it).
#[inline]
pub fn ns_hl_active() -> i32 {
    NS_HL_ACTIVE.load(Ordering::Relaxed)
}

/// Set `ns_hl_active`.
#[inline]
pub fn set_ns_hl_active(value: i32) {
    NS_HL_ACTIVE.store(value, Ordering::Relaxed);
}

/// Fast highlight namespace id set by `nvim_set_hl_ns_fast` (`ns_hl_fast`, default `-1`).
#[inline]
pub fn ns_hl_fast() -> i32 {
    NS_HL_FAST.load(Ordering::Relaxed)
}

/// Set `ns_hl_fast`.
#[inline]
pub fn set_ns_hl_fast(value: i32) {
    NS_HL_FAST.store(value, Ordering::Relaxed);
}

/// Window highlight namespace id (`ns_hl_win`, default `-1`).
#[inline]
pub fn ns_hl_win() -> i32 {
    NS_HL_WIN.load(Ordering::Relaxed)
}

/// Set `ns_hl_win`.
#[inline]
pub fn set_ns_hl_win(value: i32) {
    NS_HL_WIN.store(value, Ordering::Relaxed);
}

/// Provider call nesting depth (`provider_call_nesting`).
#[inline]
pub fn provider_call_nesting() -> i32 {
    PROVIDER_CALL_NESTING.load(Ordering::Relaxed)
}

/// Set `provider_call_nesting`.
#[inline]
pub fn set_provider_call_nesting(value: i32) {
    PROVIDER_CALL_NESTING.store(value, Ordering::Relaxed);
}

/// Line count for reselecting Visual area (`resel_VIsual_line_count`).
#[inline]
pub fn resel_visual_line_count() -> i32 {
    RESEL_VISUAL_LINE_COUNT.load(Ordering::Relaxed)
}

/// Set `resel_VIsual_line_count`.
#[inline]
pub fn set_resel_visual_line_count(value: i32) {
    RESEL_VISUAL_LINE_COUNT.store(value, Ordering::Relaxed);
}

/// Mode for reselecting Visual area (`resel_VIsual_mode`).
#[inline]
pub fn resel_visual_mode() -> i32 {
    RESEL_VISUAL_MODE.load(Ordering::Relaxed)
}

/// Set `resel_VIsual_mode`.
#[inline]
pub fn set_resel_visual_mode(value: i32) {
    RESEL_VISUAL_MODE.store(value, Ordering::Relaxed);
}

/// Virtual column for reselecting Visual area (`resel_VIsual_vcol`).
#[inline]
pub fn resel_visual_vcol() -> i32 {
    RESEL_VISUAL_VCOL.load(Ordering::Relaxed)
}

/// Set `resel_VIsual_vcol`.
#[inline]
pub fn set_resel_visual_vcol(value: i32) {
    RESEL_VISUAL_VCOL.store(value, Ordering::Relaxed);
}

/// Screen column where `'ruler'` starts (`ru_col`).
#[inline]
pub fn ru_col() -> i32 {
    RU_COL.load(Ordering::Relaxed)
}

/// Set `ru_col`.
#[inline]
pub fn set_ru_col(value: i32) {
    RU_COL.store(value, Ordering::Relaxed);
}

/// Whether to skip `win_fix_cursor` (`skip_win_fix_cursor`).
#[inline]
pub fn skip_win_fix_cursor() -> bool {
    SKIP_WIN_FIX_CURSOR.load(Ordering::Relaxed)
}

/// Set `skip_win_fix_cursor`.
#[inline]
pub fn set_skip_win_fix_cursor(value: bool) {
    SKIP_WIN_FIX_CURSOR.store(value, Ordering::Relaxed);
}

/// Nesting count disallowing tabpage moves (`tabpage_move_disallowed`).
#[inline]
pub fn tabpage_move_disallowed() -> i32 {
    TABPAGE_MOVE_DISALLOWED.load(Ordering::Relaxed)
}

/// Set `tabpage_move_disallowed`.
#[inline]
pub fn set_tabpage_move_disallowed(value: i32) {
    TABPAGE_MOVE_DISALLOWED.store(value, Ordering::Relaxed);
}

/// Saved cmdheight for UI refresh (`ui_refresh_cmdheight`, default `true`).
#[inline]
pub fn ui_refresh_cmdheight() -> bool {
    UI_REFRESH_CMDHEIGHT.load(Ordering::Relaxed)
}

/// Set `ui_refresh_cmdheight`.
#[inline]
pub fn set_ui_refresh_cmdheight(value: bool) {
    UI_REFRESH_CMDHEIGHT.store(value, Ordering::Relaxed);
}

/// Sink variable for ignored return values (`vim_ignored`).
#[inline]
pub fn vim_ignored() -> i32 {
    VIM_IGNORED.load(Ordering::Relaxed)
}

/// Set `vim_ignored`.
#[inline]
pub fn set_vim_ignored(value: i32) {
    VIM_IGNORED.store(value, Ordering::Relaxed);
}

/// Total arena allocations performed (`arena_alloc_count`).
#[inline]
pub fn arena_alloc_count() -> usize {
    ARENA_ALLOC_COUNT.load(Ordering::Relaxed)
}

/// Increment `arena_alloc_count` by 1 (wrapping).
#[inline]
pub fn inc_arena_alloc_count() {
    ARENA_ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
}

/// Counter of `emsg()` calls (`called_emsg`).
#[inline]
pub fn called_emsg() -> i32 {
    CALLED_EMSG.load(Ordering::Relaxed)
}

/// Set `called_emsg`.
#[inline]
pub fn set_called_emsg(value: i32) {
    CALLED_EMSG.store(value, Ordering::Relaxed);
}

/// Adjust `called_emsg` by `delta`.
#[inline]
pub fn add_called_emsg(delta: i32) {
    CALLED_EMSG.fetch_add(delta, Ordering::Relaxed);
}

/// Line number recorded for `assert_fails()` (`emsg_assert_fails_lnum`).
#[inline]
pub fn emsg_assert_fails_lnum() -> i64 {
    EMSG_ASSERT_FAILS_LNUM.load(Ordering::Relaxed)
}

/// Set `emsg_assert_fails_lnum`.
#[inline]
pub fn set_emsg_assert_fails_lnum(value: i64) {
    EMSG_ASSERT_FAILS_LNUM.store(value, Ordering::Relaxed);
}

/// The most columns one `grid_line` event may fill (`grid_line_buf_size`).
#[inline]
pub fn grid_line_buf_size() -> usize {
    GRID_LINE_BUF_SIZE.load(Ordering::Relaxed)
}

/// Set `grid_line_buf_size`.
#[inline]
pub fn set_grid_line_buf_size(value: usize) {
    GRID_LINE_BUF_SIZE.store(value, Ordering::Relaxed);
}

/// Pending screen redraw level (`must_redraw`).
#[inline]
pub fn must_redraw() -> i32 {
    MUST_REDRAW.load(Ordering::Relaxed)
}

/// Set `must_redraw`.
#[inline]
pub fn set_must_redraw(value: i32) {
    MUST_REDRAW.store(value, Ordering::Relaxed);
}

/// Total tree-sitter Lua query parses (`tslua_query_parse_count`).
#[inline]
pub fn tslua_query_parse_count() -> u64 {
    TSLUA_QUERY_PARSE_COUNT.load(Ordering::Relaxed)
}

/// Increment `tslua_query_parse_count` by 1 (wrapping).
#[inline]
pub fn inc_tslua_query_parse_count() {
    TSLUA_QUERY_PARSE_COUNT.fetch_add(1, Ordering::Relaxed);
}

/// Current Visual mode character (`VIsual_mode`, default `b'v' as i32`).
#[inline]
pub fn visual_mode() -> i32 {
    VISUAL_MODE.load(Ordering::Relaxed)
}

/// Set `VIsual_mode`.
#[inline]
pub fn set_visual_mode(value: i32) {
    VISUAL_MODE.store(value, Ordering::Relaxed);
}

/// Autoindent column (`ai_col`).
#[inline]
pub fn ai_col() -> i32 {
    AI_COL.load(Ordering::Relaxed)
}

/// Set `ai_col`.
#[inline]
pub fn set_ai_col(value: i32) {
    AI_COL.store(value, Ordering::Relaxed);
}

/// All-buffers lock nesting count (`allbuf_lock`).
#[inline]
pub fn allbuf_lock() -> i32 {
    crate::globals_retired::allbuf_lock.load(Ordering::Relaxed)
}

/// Set `allbuf_lock`.
#[inline]
pub fn set_allbuf_lock(value: i32) {
    crate::globals_retired::allbuf_lock.store(value, Ordering::Relaxed);
}

/// Whether `inputsecret()` masks command-line characters with `*` (`cmdline_star`).
#[inline]
pub fn cmdline_star() -> i32 {
    CMDLINE_STAR.load(Ordering::Relaxed)
}

/// Set `cmdline_star`.
#[inline]
pub fn set_cmdline_star(value: i32) {
    CMDLINE_STAR.store(value, Ordering::Relaxed);
}

/// Right-to-left command-line message display (`cmdmsg_rl`).
#[inline]
pub fn cmdmsg_rl() -> bool {
    CMDMSG_RL.load(Ordering::Relaxed)
}

/// Set `cmdmsg_rl`.
#[inline]
pub fn set_cmdmsg_rl(value: bool) {
    CMDMSG_RL.store(value, Ordering::Relaxed);
}

/// Pending splice count for `curbuf` (`curbuf_splice_pending`).
#[inline]
pub fn curbuf_splice_pending() -> i32 {
    CURBUF_SPLICE_PENDING.load(Ordering::Relaxed)
}

/// Set `curbuf_splice_pending`.
#[inline]
pub fn set_curbuf_splice_pending(value: i32) {
    CURBUF_SPLICE_PENDING.store(value, Ordering::Relaxed);
}

/// Pending end-of-comment character in Insert mode (`end_comment_pending`).
#[inline]
pub fn end_comment_pending() -> i32 {
    END_COMMENT_PENDING.load(Ordering::Relaxed)
}

/// Set `end_comment_pending`.
#[inline]
pub fn set_end_comment_pending(value: i32) {
    END_COMMENT_PENDING.store(value, Ordering::Relaxed);
}

/// Whether `:match` highlight is active (`highlight_match`).
#[inline]
pub fn highlight_match() -> i32 {
    HIGHLIGHT_MATCH.load(Ordering::Relaxed)
}

/// Set `highlight_match`.
#[inline]
pub fn set_highlight_match(value: i32) {
    HIGHLIGHT_MATCH.store(value, Ordering::Relaxed);
}

/// Lines remaining before `--More--` prompt (`lines_left`, default `-1`).
#[inline]
pub fn lines_left() -> i32 {
    LINES_LEFT.load(Ordering::Relaxed)
}

/// Set `lines_left`.
#[inline]
pub fn set_lines_left(value: i32) {
    LINES_LEFT.store(value, Ordering::Relaxed);
}

/// Whether window title needs updating (`need_maketitle`, default `1`).
#[inline]
pub fn need_maketitle() -> i32 {
    NEED_MAKETITLE.load(Ordering::Relaxed)
}

/// Set `need_maketitle`.
#[inline]
pub fn set_need_maketitle(value: i32) {
    NEED_MAKETITLE.store(value, Ordering::Relaxed);
}

/// Nesting count suppressing undo sync (`no_u_sync`).
#[inline]
pub fn no_u_sync() -> i32 {
    NO_U_SYNC.load(Ordering::Relaxed)
}

/// Set `no_u_sync`.
#[inline]
pub fn set_no_u_sync(value: i32) {
    NO_U_SYNC.store(value, Ordering::Relaxed);
}

/// Original line count before a change (`orig_line_count`).
#[inline]
pub fn orig_line_count() -> i32 {
    ORIG_LINE_COUNT.load(Ordering::Relaxed)
}

/// Set `orig_line_count`.
#[inline]
pub fn set_orig_line_count(value: i32) {
    ORIG_LINE_COUNT.store(value, Ordering::Relaxed);
}

/// Cursor line number for `CurSearch` highlighting (`search_hl_has_cursor_lnum`).
#[inline]
pub fn search_hl_has_cursor_lnum() -> i32 {
    SEARCH_HL_HAS_CURSOR_LNUM.load(Ordering::Relaxed)
}

/// Set `search_hl_has_cursor_lnum`.
#[inline]
pub fn set_search_hl_has_cursor_lnum(value: i32) {
    SEARCH_HL_HAS_CURSOR_LNUM.store(value, Ordering::Relaxed);
}

/// Nesting count of executing autocommands (`autocmd_busy`).
#[inline]
pub fn autocmd_busy() -> i32 {
    AUTOCMD_BUSY.load(Ordering::Relaxed)
}

/// Set `autocmd_busy`.
#[inline]
pub fn set_autocmd_busy(value: i32) {
    AUTOCMD_BUSY.store(value, Ordering::Relaxed);
}

/// Whether smartindent can be applied (`can_si`).
#[inline]
pub fn can_si() -> bool {
    CAN_SI.load(Ordering::Relaxed)
}

/// Set `can_si`.
#[inline]
pub fn set_can_si(value: bool) {
    CAN_SI.store(value, Ordering::Relaxed);
}

/// Whether smartindent can unindent on backspace (`can_si_back`).
#[inline]
pub fn can_si_back() -> bool {
    CAN_SI_BACK.load(Ordering::Relaxed)
}

/// Set `can_si_back`.
#[inline]
pub fn set_can_si_back(value: bool) {
    CAN_SI_BACK.store(value, Ordering::Relaxed);
}

/// Whether autoindent was applied on the current line (`did_ai`).
#[inline]
pub fn did_ai() -> bool {
    DID_AI.load(Ordering::Relaxed)
}

/// Set `did_ai`.
#[inline]
pub fn set_did_ai(value: bool) {
    DID_AI.store(value, Ordering::Relaxed);
}

/// Whether smartindent was applied on the current line (`did_si`).
#[inline]
pub fn did_si() -> bool {
    DID_SI.load(Ordering::Relaxed)
}

/// Set `did_si`.
#[inline]
pub fn set_did_si(value: bool) {
    DID_SI.store(value, Ordering::Relaxed);
}

/// Nesting count inhibiting buffer line deletion (`inhibit_delete_count`).
#[inline]
pub fn inhibit_delete_count() -> i32 {
    INHIBIT_DELETE_COUNT.load(Ordering::Relaxed)
}

/// Set `inhibit_delete_count`.
#[inline]
pub fn set_inhibit_delete_count(value: i32) {
    INHIBIT_DELETE_COUNT.store(value, Ordering::Relaxed);
}

/// Whether `'keymodel'` includes `stopsel` (`km_stopsel`).
#[inline]
pub fn km_stopsel() -> bool {
    KM_STOPSEL.load(Ordering::Relaxed)
}

/// Set `km_stopsel`.
#[inline]
pub fn set_km_stopsel(value: bool) {
    KM_STOPSEL.store(value, Ordering::Relaxed);
}

/// Overruled `'magic'` setting (`magic_overruled`).
#[inline]
pub fn magic_overruled() -> i32 {
    MAGIC_OVERRULED.load(Ordering::Relaxed)
}

/// Set `magic_overruled`.
#[inline]
pub fn set_magic_overruled(value: i32) {
    MAGIC_OVERRULED.store(value, Ordering::Relaxed);
}

/// Width of `'ruler'` (`ru_wid`).
#[inline]
pub fn ru_wid() -> i32 {
    RU_WID.load(Ordering::Relaxed)
}

/// Set `ru_wid`.
#[inline]
pub fn set_ru_wid(value: i32) {
    RU_WID.store(value, Ordering::Relaxed);
}

/// Last line for search highlighting (`search_last_line`, default `i32::MAX`).
#[inline]
pub fn search_last_line() -> i32 {
    SEARCH_LAST_LINE.load(Ordering::Relaxed)
}

/// Set `search_last_line`.
#[inline]
pub fn set_search_last_line(value: i32) {
    SEARCH_LAST_LINE.store(value, Ordering::Relaxed);
}

/// Whether started in silent Ex mode (`-s`, `silent_mode`).
#[inline]
pub fn silent_mode() -> bool {
    SILENT_MODE.load(Ordering::Relaxed)
}

/// Set `silent_mode`.
#[inline]
pub fn set_silent_mode(value: bool) {
    SILENT_MODE.store(value, Ordering::Relaxed);
}

/// Virtual-replace lines changed counter (`vr_lines_changed`).
#[inline]
pub fn vr_lines_changed() -> i32 {
    VR_LINES_CHANGED.load(Ordering::Relaxed)
}

/// Set `vr_lines_changed`.
#[inline]
pub fn set_vr_lines_changed(value: i32) {
    VR_LINES_CHANGED.store(value, Ordering::Relaxed);
}

/// Command-line window nesting level (`cmdwin_level`).
#[inline]
pub fn cmdwin_level() -> i32 {
    CMDWIN_LEVEL.load(Ordering::Relaxed)
}

/// Set `cmdwin_level`.
#[inline]
pub fn set_cmdwin_level(value: i32) {
    CMDWIN_LEVEL.store(value, Ordering::Relaxed);
}

/// Whether `:global` / `:vglobal` is executing (`global_busy`).
#[inline]
pub fn global_busy() -> i32 {
    GLOBAL_BUSY.load(Ordering::Relaxed)
}

/// Set `global_busy`.
#[inline]
pub fn set_global_busy(value: i32) {
    GLOBAL_BUSY.store(value, Ordering::Relaxed);
}

/// Whether the next message should scroll (`msg_scroll`).
#[inline]
pub fn msg_scroll() -> i32 {
    MSG_SCROLL.load(Ordering::Relaxed)
}

/// Set `msg_scroll`.
#[inline]
pub fn set_msg_scroll(value: i32) {
    MSG_SCROLL.store(value, Ordering::Relaxed);
}

/// Whether the command line needs redrawing (`redraw_cmdline`).
#[inline]
pub fn redraw_cmdline() -> bool {
    REDRAW_CMDLINE.load(Ordering::Relaxed)
}

/// Set `redraw_cmdline`.
#[inline]
pub fn set_redraw_cmdline(value: bool) {
    REDRAW_CMDLINE.store(value, Ordering::Relaxed);
}

/// Whether the command line is currently being redrawn (`redrawing_cmdline`).
#[inline]
pub fn redrawing_cmdline() -> bool {
    REDRAWING_CMDLINE.load(Ordering::Relaxed)
}

/// Set `redrawing_cmdline`.
#[inline]
pub fn set_redrawing_cmdline(value: bool) {
    REDRAWING_CMDLINE.store(value, Ordering::Relaxed);
}

/// Saved `'laststatus'` value (`save_p_ls`, default `-1`).
#[inline]
pub fn save_p_ls() -> i32 {
    SAVE_P_LS.load(Ordering::Relaxed)
}

/// Set `save_p_ls`.
#[inline]
pub fn set_save_p_ls(value: i32) {
    SAVE_P_LS.store(value, Ordering::Relaxed);
}

/// Saved `'winminheight'` value (`save_p_wmh`, default `-1`).
#[inline]
pub fn save_p_wmh() -> i32 {
    SAVE_P_WMH.load(Ordering::Relaxed)
}

/// Set `save_p_wmh`.
#[inline]
pub fn set_save_p_wmh(value: i32) {
    SAVE_P_WMH.store(value, Ordering::Relaxed);
}

/// Nesting count suppressing error messages (`emsg_off`).
#[inline]
pub fn emsg_off() -> i32 {
    EMSG_OFF.load(Ordering::Relaxed)
}

/// Set `emsg_off`.
#[inline]
pub fn set_emsg_off(value: i32) {
    EMSG_OFF.store(value, Ordering::Relaxed);
}

/// Adjust `emsg_off` by `delta`.
#[inline]
pub fn add_emsg_off(delta: i32) {
    EMSG_OFF.fetch_add(delta, Ordering::Relaxed);
}

/// Current message column (`msg_col`).
#[inline]
pub fn msg_col() -> i32 {
    MSG_COL.load(Ordering::Relaxed)
}

/// Set `msg_col`.
#[inline]
pub fn set_msg_col(value: i32) {
    MSG_COL.store(value, Ordering::Relaxed);
}

/// Nesting count for `:silent` (`msg_silent`).
#[inline]
pub fn msg_silent() -> i32 {
    MSG_SILENT.load(Ordering::Relaxed)
}

/// Set `msg_silent`.
#[inline]
pub fn set_msg_silent(value: i32) {
    MSG_SILENT.store(value, Ordering::Relaxed);
}

/// Adjust `msg_silent` by `delta`.
#[inline]
pub fn add_msg_silent(delta: i32) {
    MSG_SILENT.fetch_add(delta, Ordering::Relaxed);
}

/// Insert/Replace mode restart command (`restart_edit`).
#[inline]
pub fn restart_edit() -> i32 {
    RESTART_EDIT.load(Ordering::Relaxed)
}

/// Set `restart_edit`.
#[inline]
pub fn set_restart_edit(value: i32) {
    RESTART_EDIT.store(value, Ordering::Relaxed);
}

/// Whether 'clipboard' has a value that was given to it, also an empty one. Not so at the start and after
/// `:set clipboard&`, where the option still counts as set.
#[inline]
pub fn clipboard_given() -> bool {
    CLIPBOARD_GIVEN.load(Ordering::Relaxed)
}

/// Set whether 'clipboard' has a value that was given to it.
#[inline]
pub fn set_clipboard_given(value: bool) {
    CLIPBOARD_GIVEN.store(value, Ordering::Relaxed);
}

/// Whether the tabline needs redrawing (`redraw_tabline`).
#[inline]
pub fn redraw_tabline() -> bool {
    REDRAW_TABLINE.load(Ordering::Relaxed)
}

/// Set `redraw_tabline`.
#[inline]
pub fn set_redraw_tabline(value: bool) {
    REDRAW_TABLINE.store(value, Ordering::Relaxed);
}

/// Normal-group RGB foreground color (`normal_fg`, default `-1`).
#[inline]
pub fn normal_fg() -> i32 {
    NORMAL_FG.load(Ordering::Relaxed)
}

/// Set `normal_fg`.
#[inline]
pub fn set_normal_fg(value: i32) {
    NORMAL_FG.store(value, Ordering::Relaxed);
}

/// Normal-group RGB background color (`normal_bg`, default `-1`).
#[inline]
pub fn normal_bg() -> i32 {
    NORMAL_BG.load(Ordering::Relaxed)
}

/// Set `normal_bg`.
#[inline]
pub fn set_normal_bg(value: i32) {
    NORMAL_BG.store(value, Ordering::Relaxed);
}

/// Highlight completion flag including `"default"` (`include_default`).
#[inline]
pub fn include_default() -> i32 {
    INCLUDE_DEFAULT.load(Ordering::Relaxed)
}

/// Set `include_default`.
#[inline]
pub fn set_include_default(value: i32) {
    INCLUDE_DEFAULT.store(value, Ordering::Relaxed);
}

/// Whether `CursorHold` already fired since the last key (`did_cursorhold`, default `true`).
#[inline]
pub fn did_cursorhold() -> bool {
    DID_CURSORHOLD.load(Ordering::Relaxed)
}

/// Set `did_cursorhold`.
#[inline]
pub fn set_did_cursorhold(value: bool) {
    DID_CURSORHOLD.store(value, Ordering::Relaxed);
}

/// Nesting count of "do not redraw" sections (`RedrawingDisabled`); non-zero suppresses redraw.
#[inline]
pub fn redrawing_disabled() -> i32 {
    REDRAWING_DISABLED.load(Ordering::Relaxed)
}

/// Set `RedrawingDisabled` (used to save/restore around a forced redraw).
#[inline]
pub fn set_redrawing_disabled(value: i32) {
    REDRAWING_DISABLED.store(value, Ordering::Relaxed);
}

/// Add `delta` to `RedrawingDisabled` (wrapping, like the C `int` counter it replaces).
#[inline]
pub fn adjust_redrawing_disabled(delta: i32) {
    REDRAWING_DISABLED.fetch_add(delta, Ordering::Relaxed);
}

/// Nesting depth of active `:try` blocks (`trylevel`); non-zero makes errors throwable.
#[inline]
pub fn trylevel() -> i32 {
    TRYLEVEL.load(Ordering::Relaxed)
}

/// Set `trylevel` (save/restore around isolated execution and `:try` bookkeeping).
#[inline]
pub fn set_trylevel(value: i32) {
    TRYLEVEL.store(value, Ordering::Relaxed);
}

/// An exception is being thrown and not yet caught (`did_throw`).
#[inline]
pub fn did_throw() -> bool {
    DID_THROW.load(Ordering::Relaxed)
}

/// Set `did_throw` (raise, catch/discard, or save/restore the throwing state).
#[inline]
pub fn set_did_throw(value: bool) {
    DID_THROW.store(value, Ordering::Relaxed);
}

/// A message needs a hit-enter prompt before the screen is redrawn (`need_wait_return`).
#[inline]
pub fn need_wait_return() -> bool {
    NEED_WAIT_RETURN.load(Ordering::Relaxed)
}

/// Set `need_wait_return` (request, cancel, or save/restore the pending hit-enter prompt).
#[inline]
pub fn set_need_wait_return(value: bool) {
    NEED_WAIT_RETURN.store(value, Ordering::Relaxed);
}

/// Nesting count of sections that must not call `wait_return()` (`no_wait_return`).
#[inline]
pub fn no_wait_return() -> i32 {
    NO_WAIT_RETURN.load(Ordering::Relaxed)
}

/// Set `no_wait_return` (startup/exit forcing, or save/restore around a forced prompt).
#[inline]
pub fn set_no_wait_return(value: i32) {
    NO_WAIT_RETURN.store(value, Ordering::Relaxed);
}

/// Add `delta` to `no_wait_return` (wrapping, like the C `int` counter it replaces).
#[inline]
pub fn adjust_no_wait_return(delta: i32) {
    NO_WAIT_RETURN.fetch_add(delta, Ordering::Relaxed);
}

/// Number of screen lines the message area scrolled up (`msg_scrolled`).
#[inline]
pub fn msg_scrolled() -> i32 {
    MSG_SCROLLED.load(Ordering::Relaxed)
}

/// Set `msg_scrolled` (reset after a redraw clears the scrolled messages).
#[inline]
pub fn set_msg_scrolled(value: i32) {
    MSG_SCROLLED.store(value, Ordering::Relaxed);
}

/// Add `delta` to `msg_scrolled` (wrapping, like the C `int` counter it replaces).
#[inline]
pub fn adjust_msg_scrolled(delta: i32) {
    MSG_SCROLLED.fetch_add(delta, Ordering::Relaxed);
}

/// Screen row where the next message is drawn (`msg_row`).
#[inline]
pub fn msg_row() -> i32 {
    MSG_ROW.load(Ordering::Relaxed)
}

/// Set `msg_row` (the message cursor's screen row).
#[inline]
pub fn set_msg_row(value: i32) {
    MSG_ROW.store(value, Ordering::Relaxed);
}

/// An error inside `:try` forces the rest of the command to abort (`force_abort`).
#[inline]
pub fn force_abort() -> bool {
    FORCE_ABORT.load(Ordering::Relaxed)
}

/// Set `force_abort` (raised by a nested error, cleared/saved around `:try` and `:normal`).
#[inline]
pub fn set_force_abort(value: bool) {
    FORCE_ABORT.store(value, Ordering::Relaxed);
}

/// Count of error messages given since it was last reset (`did_emsg`).
#[inline]
pub fn did_emsg() -> i32 {
    DID_EMSG.load(Ordering::Relaxed)
}

/// Set `did_emsg` (cleared before a check, restored after a saved scope).
#[inline]
pub fn set_did_emsg(value: i32) {
    DID_EMSG.store(value, Ordering::Relaxed);
}

/// Add `delta` to `did_emsg` (wrapping, like the C `int` counter it replaces).
#[inline]
pub fn adjust_did_emsg(delta: i32) {
    DID_EMSG.fetch_add(delta, Ordering::Relaxed);
}

/// Reset `did_emsg` to 0 and return the previous count (save-and-clear around a nested scope).
#[inline]
pub fn take_did_emsg() -> i32 {
    DID_EMSG.swap(0, Ordering::Relaxed)
}

/// The user interrupted the current operation with CTRL-C (`got_int`).
#[inline]
pub fn got_int() -> bool {
    GOT_INT.load(Ordering::Relaxed)
}

/// Set `got_int` (raised by the interrupt check, cleared once the interrupt is handled).
#[inline]
pub fn set_got_int(value: bool) {
    GOT_INT.store(value, Ordering::Relaxed);
}

/// Clear `got_int` and return whether it was set (consume a pending interrupt).
#[inline]
pub fn take_got_int() -> bool {
    GOT_INT.swap(false, Ordering::Relaxed)
}

/// Window-split flags (`WSP_*`) the next tag/window command opens its split with.
#[inline]
pub fn postponed_split_flags() -> i32 {
    POSTPONED_SPLIT_FLAGS.load(Ordering::Relaxed)
}

/// Set the postponed window-split flags.
#[inline]
pub fn set_postponed_split_flags(value: i32) {
    POSTPONED_SPLIT_FLAGS.store(value, Ordering::Relaxed);
}

/// Non-zero while error messages are suppressed (`:silent!`, `try` probes, internal silent compiles).
#[inline]
pub fn emsg_silent() -> i32 {
    EMSG_SILENT.load(Ordering::Relaxed)
}

/// Set the error-silence counter.
#[inline]
pub fn set_emsg_silent(value: i32) {
    EMSG_SILENT.store(value, Ordering::Relaxed);
}

/// Add `delta` to `emsg_silent` (wrapping, like the C `int` counter it replaces).
#[inline]
pub fn adjust_emsg_silent(delta: i32) {
    EMSG_SILENT.fetch_add(delta, Ordering::Relaxed);
}

/// True while `assert_fails()` runs its command (errors are captured, not shown).
#[inline]
pub fn in_assert_fails() -> bool {
    IN_ASSERT_FAILS.load(Ordering::Relaxed)
}

/// Set the `assert_fails()` in-progress flag.
#[inline]
pub fn set_in_assert_fails(value: bool) {
    IN_ASSERT_FAILS.store(value, Ordering::Relaxed);
}

/// True when the message area must be cleared to end-of-screen before the next message (set by `:echo` with a pending clear).
#[inline]
pub fn need_clr_eos() -> bool {
    NEED_CLR_EOS.load(Ordering::Relaxed)
}

/// Set the pending clear-to-end-of-screen flag.
#[inline]
pub fn set_need_clr_eos(value: bool) {
    NEED_CLR_EOS.store(value, Ordering::Relaxed);
}

/// True when the next message must not wait for a key press or delay (mode message after `:normal`, search wrap).
#[inline]
pub fn msg_nowait() -> bool {
    MSG_NOWAIT.load(Ordering::Relaxed)
}

/// Set the no-wait-for-next-message flag.
#[inline]
pub fn set_msg_nowait(value: bool) {
    MSG_NOWAIT.store(value, Ordering::Relaxed);
}

/// True while output must not stop at the more-prompt (`:intro`, shell output, completion listings).
#[inline]
pub fn msg_no_more() -> bool {
    MSG_NO_MORE.load(Ordering::Relaxed)
}

/// Set the suppress-more-prompt flag.
#[inline]
pub fn set_msg_no_more(value: bool) {
    MSG_NO_MORE.store(value, Ordering::Relaxed);
}

/// True while `:@r` executes register lines as Ex commands (a leading `:` is skipped on read).
#[inline]
pub fn exec_from_reg() -> bool {
    EXEC_FROM_REG.load(Ordering::Relaxed)
}

/// Set the executing-register-as-Ex flag.
#[inline]
pub fn set_exec_from_reg(value: bool) {
    EXEC_FROM_REG.store(value, Ordering::Relaxed);
}

/// True when the command loop must check, after the current command, whether a pending `:finish` / `:return` now completes (set when leaving a nested script or function level).
#[inline]
pub fn check_cstack() -> bool {
    CHECK_CSTACK.load(Ordering::Relaxed)
}

/// Set the check-condition-stack flag.
#[inline]
pub fn set_check_cstack(value: bool) {
    CHECK_CSTACK.store(value, Ordering::Relaxed);
}

/// True when the user answered `q` at the more-prompt: pending output is dropped until the next command.
#[inline]
pub fn quit_more() -> bool {
    QUIT_MORE.load(Ordering::Relaxed)
}

/// Set the quit-at-more-prompt flag.
#[inline]
pub fn set_quit_more(value: bool) {
    QUIT_MORE.store(value, Ordering::Relaxed);
}

/// Whether stderr is a TTY (default `true`; set once at startup).
#[inline]
pub fn stderr_isatty() -> bool {
    STDERR_ISATTY.load(Ordering::Relaxed)
}

/// Set whether stderr is a TTY.
#[inline]
pub fn set_stderr_isatty(value: bool) {
    STDERR_ISATTY.store(value, Ordering::Relaxed);
}

/// True while `-r` / `:recover` recovers a swap file (no swap file is created, read messages change).
#[inline]
pub fn recoverymode() -> bool {
    RECOVERYMODE.load(Ordering::Relaxed)
}

/// Set the swap-file recovery mode flag.
#[inline]
pub fn set_recoverymode(value: bool) {
    RECOVERYMODE.store(value, Ordering::Relaxed);
}

/// True when the UI client forwards its non-TTY stdin to the embedded server (set at startup, cleared once consumed).
#[inline]
pub fn ui_client_forward_stdin() -> bool {
    UI_CLIENT_FORWARD_STDIN.load(Ordering::Relaxed)
}

/// Set the UI-client stdin forwarding flag.
#[inline]
pub fn set_ui_client_forward_stdin(value: bool) {
    UI_CLIENT_FORWARD_STDIN.store(value, Ordering::Relaxed);
}

/// True once file timestamps were checked for the current command (avoids re-checking on every focus/stuff-empty event).
#[inline]
pub fn did_check_timestamps() -> bool {
    DID_CHECK_TIMESTAMPS.load(Ordering::Relaxed)
}

/// Set the timestamps-already-checked flag.
#[inline]
pub fn set_did_check_timestamps(value: bool) {
    DID_CHECK_TIMESTAMPS.store(value, Ordering::Relaxed);
}

/// True when the next `:!` must also be recorded for redo (filter operator without the `!` cpo flag).
#[inline]
pub fn bangredo() -> bool {
    BANGREDO.load(Ordering::Relaxed)
}

/// Set the record-`:!`-for-redo flag.
#[inline]
pub fn set_bangredo(value: bool) {
    BANGREDO.store(value, Ordering::Relaxed);
}

/// True when typeahead was filled from outside the input loop (`nvim_input`, `feedkeys`), so a pending `vgetc()` must re-check.
#[inline]
pub fn typebuf_was_filled() -> bool {
    TYPEBUF_WAS_FILLED.load(Ordering::Relaxed)
}

/// Set the typeahead-was-filled flag.
#[inline]
pub fn set_typebuf_was_filled(value: bool) {
    TYPEBUF_WAS_FILLED.store(value, Ordering::Relaxed);
}

/// True when the last mouse click landed past the end of the line.
#[inline]
pub fn mouse_past_eol() -> bool {
    MOUSE_PAST_EOL.load(Ordering::Relaxed)
}

/// Set the mouse-click-past-end-of-line flag.
#[inline]
pub fn set_mouse_past_eol(value: bool) {
    MOUSE_PAST_EOL.store(value, Ordering::Relaxed);
}

/// True once the swap-file write error message was shown, so it is not repeated until a write succeeds.
#[inline]
pub fn did_swapwrite_msg() -> bool {
    DID_SWAPWRITE_MSG.load(Ordering::Relaxed)
}

/// Set the swap-file write error reported flag.
#[inline]
pub fn set_did_swapwrite_msg(value: bool) {
    DID_SWAPWRITE_MSG.store(value, Ordering::Relaxed);
}

/// Register name of the last finished `q` recording (`reg_recorded()`, `@@` after `q`; 0 when none).
#[inline]
pub fn reg_recorded() -> i32 {
    REG_RECORDED.load(Ordering::Relaxed)
}

/// Set the last recorded register name.
#[inline]
pub fn set_reg_recorded(value: i32) {
    REG_RECORDED.store(value, Ordering::Relaxed);
}

/// Whether `'keymodel'` includes `startsel` (`km_startsel`).
#[inline]
pub fn km_startsel() -> bool {
    KM_STARTSEL.load(Ordering::Relaxed)
}

/// Set `km_startsel`.
#[inline]
pub fn set_km_startsel(value: bool) {
    KM_STARTSEL.store(value, Ordering::Relaxed);
}

/// Mouse drag scroll-offset mode (`mouse_dragging`): 0 when not dragging, 1 to keep the cursor inside 'scrolloff', 2 to drag to the top row.
#[inline]
pub fn mouse_dragging() -> i32 {
    MOUSE_DRAGGING.load(Ordering::Relaxed)
}

/// Set `mouse_dragging`.
#[inline]
pub fn set_mouse_dragging(value: i32) {
    MOUSE_DRAGGING.store(value, Ordering::Relaxed);
}

/// Whether Visual mode is Select mode (`VIsual_select`).
#[inline]
pub fn visual_select() -> bool {
    VISUAL_SELECT.load(Ordering::Relaxed)
}

/// Set `VIsual_select`.
#[inline]
pub fn set_visual_select(value: bool) {
    VISUAL_SELECT.store(value, Ordering::Relaxed);
}

/// Whether an operator is pending and the next motion finishes it (`finish_op`).
#[inline]
pub fn finish_op() -> bool {
    FINISH_OP.load(Ordering::Relaxed)
}

/// Set `finish_op`.
#[inline]
pub fn set_finish_op(value: bool) {
    FINISH_OP.store(value, Ordering::Relaxed);
}

/// Set `finish_op` to `value` and return the previous value (save/restore
/// around nested operator or Insert-mode execution).
#[inline]
pub fn replace_finish_op(value: bool) -> bool {
    FINISH_OP.swap(value, Ordering::Relaxed)
}

/// 'virtualedit' state for the running operator (C `TriState virtual_op`).
///
/// Every state but `Unset` overrides `virtual_active()`, so a state set for the
/// duration of an operator must be put back to `Unset` when it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum VirtualOp {
    /// No operator is running: `virtual_active()` asks the 'virtualedit' option.
    Unset = -1,
    Off = 0,
    On = 1,
}

impl VirtualOp {
    /// C truth value of the `TriState`: `kNone` is non-zero, so `Unset` counts as on.
    #[inline]
    pub const fn is_on(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// The forced answer for `virtual_active()`, or `None` when the option decides.
    #[inline]
    pub const fn forced(self) -> Option<bool> {
        match self {
            Self::Unset => None,
            Self::Off => Some(false),
            Self::On => Some(true),
        }
    }

    const fn from_stored(value: i32) -> Self {
        match value {
            0 => Self::Off,
            1 => Self::On,
            _ => Self::Unset,
        }
    }
}

impl From<bool> for VirtualOp {
    fn from(active: bool) -> Self {
        if active { Self::On } else { Self::Off }
    }
}

/// Current `virtual_op`.
#[inline]
pub fn virtual_op() -> VirtualOp {
    VirtualOp::from_stored(VIRTUAL_OP.load(Ordering::Relaxed))
}

/// Set `virtual_op`.
#[inline]
pub fn set_virtual_op(value: VirtualOp) {
    VIRTUAL_OP.store(value as i32, Ordering::Relaxed);
}

/// Set `virtual_op` and return the previous value (save/restore around callbacks).
#[inline]
pub fn replace_virtual_op(value: VirtualOp) -> VirtualOp {
    VirtualOp::from_stored(VIRTUAL_OP.swap(value as i32, Ordering::Relaxed))
}

/// Nesting depth that lets special keys through while `no_mapping` is set (`allow_keys`).
#[inline]
pub fn allow_keys() -> i32 {
    ALLOW_KEYS.load(Ordering::Relaxed)
}

/// Set `allow_keys`.
#[inline]
pub fn set_allow_keys(value: i32) {
    ALLOW_KEYS.store(value, Ordering::Relaxed);
}

/// Add `delta` to `allow_keys` (wrapping, like the C `int` counter it replaces).
#[inline]
pub fn adjust_allow_keys(delta: i32) {
    ALLOW_KEYS.fetch_add(delta, Ordering::Relaxed);
}

/// Number of terminal colors (`t_colors`, default 256).
#[inline]
pub fn t_colors() -> i32 {
    T_COLORS.load(Ordering::Relaxed)
}

/// Set `t_colors`.
#[inline]
pub fn set_t_colors(value: i32) {
    T_COLORS.store(value, Ordering::Relaxed);
}

/// Whether the last key came from the user typing (not a mapping, register or script) (`KeyTyped`).
#[inline]
pub fn key_typed() -> bool {
    KEY_TYPED.load(Ordering::Relaxed)
}

/// Record whether the last key was typed by the user (`KeyTyped`).
#[inline]
pub fn set_key_typed(value: bool) {
    KEY_TYPED.store(value, Ordering::Relaxed);
}

/// Screen row where the command line starts (`cmdline_row`).
#[inline]
pub fn cmdline_row() -> i32 {
    CMDLINE_ROW.load(Ordering::Relaxed)
}

/// Set the screen row where the command line starts (`cmdline_row`).
#[inline]
pub fn set_cmdline_row(value: i32) {
    CMDLINE_ROW.store(value, Ordering::Relaxed);
}

/// Add `delta` to `cmdline_row` (wrapping, like the C `int` counter it replaces).
#[inline]
pub fn adjust_cmdline_row(delta: i32) {
    CMDLINE_ROW.fetch_add(delta, Ordering::Relaxed);
}

/// Secure-mode level: non-zero while sourcing an untrusted exrc/modeline/tag command; 2 once a forbidden command was attempted (`secure`).
#[inline]
pub fn secure() -> i32 {
    SECURE.load(Ordering::Relaxed)
}

/// Set the secure-mode level (`secure`).
#[inline]
pub fn set_secure(value: i32) {
    SECURE.store(value, Ordering::Relaxed);
}

/// Sandbox nesting depth; non-zero while evaluating untrusted expressions (`sandbox`).
#[inline]
pub fn sandbox() -> i32 {
    SANDBOX.load(Ordering::Relaxed)
}

/// Set the sandbox nesting depth (`sandbox`).
#[inline]
pub fn set_sandbox(value: i32) {
    SANDBOX.store(value, Ordering::Relaxed);
}

/// Add `delta` to `sandbox` (wrapping, like the C `int` counter it replaces).
#[inline]
pub fn adjust_sandbox(delta: i32) {
    SANDBOX.fetch_add(delta, Ordering::Relaxed);
}

/// Whether the editor is exiting (`exiting`).
#[inline]
pub fn exiting() -> bool {
    EXITING.load(Ordering::Relaxed)
}

/// Mark whether the editor is exiting (`exiting`).
#[inline]
pub fn set_exiting(value: bool) {
    EXITING.store(value, Ordering::Relaxed);
}

/// Whether garbagecollect(1) asked for a final collection at exit (`garbage_collect_at_exit`).
#[inline]
pub fn garbage_collect_at_exit() -> bool {
    GARBAGE_COLLECT_AT_EXIT.load(Ordering::Relaxed)
}

/// Request (or clear) a final garbage collection at exit (`garbage_collect_at_exit`).
#[inline]
pub fn set_garbage_collect_at_exit(value: bool) {
    GARBAGE_COLLECT_AT_EXIT.store(value, Ordering::Relaxed);
}

/// Whether messages scrolled the screen since the last redraw (`msg_did_scroll`).
#[inline]
pub fn msg_did_scroll() -> bool {
    MSG_DID_SCROLL.load(Ordering::Relaxed)
}

/// Record whether messages scrolled the screen (`msg_did_scroll`).
#[inline]
pub fn set_msg_did_scroll(value: bool) {
    MSG_DID_SCROLL.store(value, Ordering::Relaxed);
}

/// Whether the popup menu must be redrawn on the next screen update (`must_redraw_pum`).
#[inline]
pub fn must_redraw_pum() -> bool {
    MUST_REDRAW_PUM.load(Ordering::Relaxed)
}

/// Request (or clear) a popup-menu redraw (`must_redraw_pum`).
#[inline]
pub fn set_must_redraw_pum(value: bool) {
    MUST_REDRAW_PUM.store(value, Ordering::Relaxed);
}

/// Whether diff mode needs a redraw of the current tab page (`need_diff_redraw`).
#[inline]
pub fn need_diff_redraw() -> bool {
    NEED_DIFF_REDRAW.load(Ordering::Relaxed)
}

/// Request (or clear) a diff-mode redraw (`need_diff_redraw`).
#[inline]
pub fn set_need_diff_redraw(value: bool) {
    NEED_DIFF_REDRAW.store(value, Ordering::Relaxed);
}

/// Whether message redirection (:redir) is temporarily suspended (`redir_off`).
#[inline]
pub fn redir_off() -> bool {
    REDIR_OFF.load(Ordering::Relaxed)
}

/// Suspend or resume message redirection (`redir_off`).
#[inline]
pub fn set_redir_off(value: bool) {
    REDIR_OFF.store(value, Ordering::Relaxed);
}

/// Whether `$NVIM_TEST` was set at startup (`nvim_testing`).
#[inline]
pub fn nvim_testing() -> bool {
    NVIM_TESTING.load(Ordering::Relaxed)
}

/// Record whether the editor runs under the test harness (`nvim_testing`).
#[inline]
pub fn set_nvim_testing(value: bool) {
    NVIM_TESTING.store(value, Ordering::Relaxed);
}

/// Whether an error must not be turned into an exception (`suppress_errthrow`).
#[inline]
pub fn suppress_errthrow() -> bool {
    SUPPRESS_ERRTHROW.load(Ordering::Relaxed)
}

/// Suppress (or allow) converting errors into exceptions (`suppress_errthrow`).
#[inline]
pub fn set_suppress_errthrow(value: bool) {
    SUPPRESS_ERRTHROW.store(value, Ordering::Relaxed);
}

/// Wildmenu display state: 0 hidden, 1 on the status line, 2 on the message grid (`wild_menu_showing`).
#[inline]
pub fn wild_menu_showing() -> i32 {
    WILD_MENU_SHOWING.load(Ordering::Relaxed)
}

/// Set the wildmenu display state (`wild_menu_showing`).
#[inline]
pub fn set_wild_menu_showing(value: i32) {
    WILD_MENU_SHOWING.store(value, Ordering::Relaxed);
}

/// Whether redraw requests are suppressed (set while the status line is built during a screen update).
#[inline]
pub fn redraw_not_allowed() -> bool {
    REDRAW_NOT_ALLOWED.load(Ordering::Relaxed)
}

/// Set whether redraw requests are suppressed.
#[inline]
pub fn set_redraw_not_allowed(value: bool) {
    REDRAW_NOT_ALLOWED.store(value, Ordering::Relaxed);
}

/// Whether Visual mode is active (C `VIsual_active`).
#[inline]
pub fn visual_active() -> bool {
    VISUAL_ACTIVE.load(Ordering::Relaxed)
}

/// Set whether Visual mode is active.
#[inline]
pub fn set_visual_active(value: bool) {
    VISUAL_ACTIVE.store(value, Ordering::Relaxed);
}

/// Startup phase (C `starting`): NO_SCREEN (2) before the screen is up, NO_BUFFERS (1) before buffers load, 0 once running.
#[inline]
pub fn starting() -> i32 {
    crate::globals_retired::starting.load(Ordering::Relaxed)
}

/// Whether typed-ahead input is to be ignored (C `test_disable_char_avail`). Only a test script sets it, through LuaJIT's FFI.
#[inline]
pub fn char_avail_disabled() -> bool {
    crate::globals_retired::test_disable_char_avail.load(Ordering::Relaxed)
}

/// Set the startup phase.
#[inline]
pub fn set_starting(value: i32) {
    crate::globals_retired::starting.store(value, Ordering::Relaxed);
}

/// Line whose spelling highlight must be redrawn when leaving the insert position (C `spell_redraw_lnum`; 0 = none).
#[inline]
pub fn spell_redraw_lnum() -> i32 {
    SPELL_REDRAW_LNUM.load(Ordering::Relaxed)
}

/// Set the line to redraw for spelling (0 = none).
#[inline]
pub fn set_spell_redraw_lnum(value: i32) {
    SPELL_REDRAW_LNUM.store(value, Ordering::Relaxed);
}

/// Namespace of the `vim.ui_attach()` callback currently running (C `ui_event_ns_id`; 0 = none).
#[inline]
pub fn ui_event_ns_id() -> u32 {
    UI_EVENT_NS_ID.load(Ordering::Relaxed)
}

/// Set the namespace of the running `vim.ui_attach()` callback (0 = none).
#[inline]
pub fn set_ui_event_ns_id(value: u32) {
    UI_EVENT_NS_ID.store(value, Ordering::Relaxed);
}

/// Lua function ref replayed by `.` after a `<Cmd>lua` mapping (`repeat_luaref`;
/// default `LUA_NOREF` = `-2`).
#[inline]
pub fn repeat_luaref() -> i32 {
    REPEAT_LUAREF.load(Ordering::Relaxed)
}

/// Set `repeat_luaref`.
#[inline]
pub fn set_repeat_luaref(value: i32) {
    REPEAT_LUAREF.store(value, Ordering::Relaxed);
}

/// Channel id of the UI that last attached, gained focus or sent input
/// (`current_ui`; `0` = none). Used by `:detach`/`:connect`.
#[inline]
pub fn current_ui() -> u64 {
    CURRENT_UI.load(Ordering::Relaxed)
}

/// Set `current_ui`.
#[inline]
pub fn set_current_ui(value: u64) {
    CURRENT_UI.store(value, Ordering::Relaxed);
}

/// Startup `--luamod-dev`: load the Lua stdlib from runtime files instead of the embedded/preloaded copies (`nlua_disable_preload`).
#[inline]
pub fn nlua_disable_preload() -> bool {
    NLUA_DISABLE_PRELOAD.load(Ordering::Relaxed)
}

/// Set `nlua_disable_preload`.
#[inline]
pub fn set_nlua_disable_preload(value: bool) {
    NLUA_DISABLE_PRELOAD.store(value, Ordering::Relaxed);
}

/// Row of the message grid on the screen (`msg_grid_pos`); messages scroll it up.
#[inline]
pub fn msg_grid_pos() -> i32 {
    MSG_GRID_POS.load(Ordering::Relaxed)
}

/// Move the message grid to screen row `value`.
#[inline]
pub fn set_msg_grid_pos(value: i32) {
    MSG_GRID_POS.store(value, Ordering::Relaxed);
}

/// Active UI client channel ID (`ui_client_channel_id`, `0` when not a UI client).
#[inline]
pub fn ui_client_channel_id() -> u64 {
    UI_CLIENT_CHANNEL_ID.load(Ordering::Relaxed)
}

/// Set `ui_client_channel_id`.
#[inline]
pub fn set_ui_client_channel_id(value: u64) {
    UI_CLIENT_CHANNEL_ID.store(value, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    #[test]
    fn pum_want_set_get_clear_active() {
        let cell = PumWantCell::new();
        assert_eq!(cell.get(), PumWant::default());
        let want = PumWant {
            active: true,
            item: 3,
            insert: true,
            finish: false,
        };
        cell.set(want);
        assert_eq!(cell.get(), want);
        cell.clear_active();
        assert_eq!(
            cell.get(),
            PumWant {
                active: false,
                ..want
            }
        );
    }

    #[test]
    fn showcmd_buf_update_roundtrip() {
        let saved = showcmd_buf();
        let n = update_showcmd_buf(|b| {
            b[..3].copy_from_slice(b"2d\0");
            2
        });
        assert_eq!(n, 2);
        assert_eq!(&showcmd_buf()[..3], b"2d\0");
        update_showcmd_buf(|b| *b = saved);
        assert_eq!(showcmd_buf(), saved);
    }

    #[test]
    fn edit_submode_parts_are_independent_copies() {
        let saved = [EditSubmode::Mode, EditSubmode::Pre, EditSubmode::Extra].map(edit_submode);
        set_edit_submode(EditSubmode::Mode, Some(c" Keyword completion"));
        set_edit_submode(EditSubmode::Extra, Some(c"match 1 of 2"));
        set_edit_submode(EditSubmode::Pre, None);
        assert!(has_edit_submode(EditSubmode::Mode));
        assert!(!has_edit_submode(EditSubmode::Pre));
        assert_eq!(
            edit_submode(EditSubmode::Extra).as_deref(),
            Some(c"match 1 of 2")
        );
        set_edit_submode(EditSubmode::Extra, None);
        assert_eq!(edit_submode(EditSubmode::Extra), None);
        assert_eq!(
            edit_submode(EditSubmode::Mode).as_deref(),
            Some(c" Keyword completion")
        );
        for (part, text) in [EditSubmode::Mode, EditSubmode::Pre, EditSubmode::Extra]
            .into_iter()
            .zip(saved)
        {
            set_edit_submode(part, text.as_deref());
        }
    }

    #[test]
    fn last_chdir_reason_tracks_autochdir() {
        let saved = last_chdir_reason().is_some();
        set_chdir_by_autochdir(true);
        assert_eq!(last_chdir_reason(), Some(c"autochdir"));
        set_chdir_by_autochdir(false);
        assert_eq!(last_chdir_reason(), None);
        set_chdir_by_autochdir(saved);
    }

    #[test]
    fn user_hl_attrs_set_get_per_slot() {
        let table = UserHlAttrs::new();
        table.set(0, 7);
        table.set(8, 42);
        assert_eq!((table.get(0), table.get(1), table.get(8)), (7, 0, 42));
    }

    #[test]
    fn shared_cstr_pack_shares_one_buffer() {
        let [a, none, b] =
            SharedCStr::pack([Some(&b"x\\y"[..]), None, Some(&b"tail"[..])], |i, s| {
                if i == 0 {
                    s.iter_mut()
                        .filter(|c| **c == b'\\')
                        .for_each(|c| *c = b'/');
                }
            });
        let (a, b) = (a.unwrap(), b.unwrap());
        assert!(none.is_none());
        assert_eq!((a.as_c_str(), b.as_c_str()), (c"x/y", c"tail"));
        assert!(std::sync::Arc::ptr_eq(&a.buf, &b.buf));
        assert_eq!(SharedCStr::new(c"").as_c_str(), c"");
    }

    #[test]
    fn shared_cstr_cell_replace_keeps_old_value() {
        let cell = SharedCStrCell::new();
        let old = SharedCStr::new(c"a.txt");
        assert!(cell.replace(Some(old.clone())).is_none());
        let prev = cell.replace(Some(SharedCStr::new(c"/full/a.txt"))).unwrap();
        assert_eq!(prev.as_c_str(), c"a.txt");
        assert_eq!(cell.get().unwrap().as_c_str(), c"/full/a.txt");
        assert_eq!(old.as_c_str(), c"a.txt");
    }

    #[test]
    fn option_flags_set_and_intersect() {
        let flags = OptionFlags::new();
        assert_eq!(flags.get(), 0);
        assert!(!flags.intersects(u32::MAX));
        flags.set(0b101);
        assert_eq!(flags.get(), 0b101);
        assert!(flags.intersects(0b110));
        assert!(!flags.intersects(0b010));
    }

    #[test]
    fn option_flags_reference_is_a_nullable_pointer() {
        assert_eq!(
            size_of::<Option<&'static OptionFlags>>(),
            size_of::<*mut u32>()
        );
    }

    #[test]
    fn breakat_is_replaced_not_merged() {
        set_breakat(b" !@");
        assert!(is_breakat(b' ') && is_breakat(b'!') && is_breakat(b'@'));
        assert!(!is_breakat(b'a'));
        set_breakat(b"a\xff");
        assert!(is_breakat(b'a') && is_breakat(0xff));
        assert!(!is_breakat(b' '));
        set_breakat(b"");
        assert!(!is_breakat(b'a'));
    }

    #[test]
    fn langmap_mapchar_identity_then_entry() {
        reset_langmap_mapchar();
        assert_eq!(langmap_mapchar(b'a'), b'a');
        assert_eq!(langmap_mapchar(255), 255);
        set_langmap_mapchar(b'q', b'w');
        assert_eq!(langmap_mapchar(b'q'), b'w');
        reset_langmap_mapchar();
        assert_eq!(langmap_mapchar(b'q'), b'q');
    }

    #[test]
    fn cstring_cell_replace_take() {
        let cell = CStringCell::new();
        assert!(!cell.is_set());
        assert_eq!(cell.replace(Some(c"echo 1".into())), None);
        assert_eq!(cell.get().as_deref(), Some(c"echo 1"));
        assert_eq!(
            cell.replace(Some(c"echo 2".into())).as_deref(),
            Some(c"echo 1")
        );
        assert_eq!(cell.take().as_deref(), Some(c"echo 2"));
        assert!(!cell.is_set());
    }

    #[test]
    fn last_mode_is_nul_padded_and_truncated() {
        let base = last_mode();
        set_last_mode(b"niI");
        assert_eq!(last_mode(), *b"niI\0");
        set_last_mode(b"v");
        assert_eq!(last_mode(), *b"v\0\0\0");
        set_last_mode(b"toolong");
        assert_eq!(last_mode(), *b"too\0");
        set_last_mode(&base[..3]);
        assert_eq!(last_mode(), base);
    }

    use super::*;

    #[test]
    fn sub_counters_and_key_stuffed_roundtrip() {
        set_sub_nsubs(0);
        set_sub_nlines(0);
        assert_eq!(sub_nsubs(), 0);
        assert_eq!(sub_nlines(), 0);

        add_sub_nsubs(3);
        add_sub_nlines(1);
        add_sub_nsubs(2);
        assert_eq!(sub_nsubs(), 5);
        assert_eq!(sub_nlines(), 1);

        set_sub_nsubs(0);
        set_sub_nlines(0);

        set_key_stuffed(true);
        assert!(key_stuffed());
        set_key_stuffed(false);
        assert!(!key_stuffed());
    }

    #[test]
    fn pillar_a2_scalar_globals_roundtrip() {
        let before = debug_tick();
        inc_debug_tick();
        assert_eq!(debug_tick(), before.wrapping_add(1));

        set_cmdwin_type(b':' as i32);
        assert_eq!(cmdwin_type(), b':' as i32);
        set_cmdwin_type(0);

        set_cmdwin_result(13);
        assert_eq!(cmdwin_result(), 13);
        set_cmdwin_result(0);

        set_mouse_grid(2);
        set_mouse_row(10);
        set_mouse_col(25);
        assert_eq!((mouse_grid(), mouse_row(), mouse_col()), (2, 10, 25));
        set_mouse_grid(0);
        set_mouse_row(0);
        set_mouse_col(0);

        set_mod_mask(0x04);
        assert_eq!(mod_mask(), 0x04);
        set_mod_mask(0);

        set_exmode_active(true);
        assert!(exmode_active());
        set_exmode_active(false);
        assert!(!exmode_active());
    }

    #[test]
    fn pillar_a3_scalar_globals_roundtrip() {
        assert_eq!(stdin_fd(), -1);
        set_stdin_fd(3);
        assert_eq!(stdin_fd(), 3);
        set_stdin_fd(-1);

        set_do_profiling(1);
        assert_eq!(do_profiling(), 1);
        set_do_profiling(0);

        add_disable_fold_update(1);
        assert_eq!(disable_fold_update(), 1);
        add_disable_fold_update(-1);
        assert_eq!(disable_fold_update(), 0);

        set_swap_exists_action(2);
        assert_eq!(swap_exists_action(), 2);
        set_swap_exists_action(0);

        set_debug_backtrace_level(4);
        assert_eq!(debug_backtrace_level(), 4);
        set_debug_backtrace_level(0);

        set_skip_redraw(true);
        assert!(skip_redraw());
        set_skip_redraw(false);

        set_updating_screen(true);
        assert!(updating_screen());
        set_updating_screen(false);

        set_clear_cmdline(true);
        assert!(clear_cmdline());
        set_clear_cmdline(false);

        set_mode_displayed(true);
        assert!(mode_displayed());
        set_mode_displayed(false);

        set_arrow_used(true);
        assert!(arrow_used());
        set_arrow_used(false);
    }

    #[test]
    fn pillar_a4_scalar_globals_roundtrip() {
        set_do_redraw(true);
        assert!(do_redraw());
        set_do_redraw(false);

        add_ex_normal_busy(1);
        assert_eq!(ex_normal_busy(), 1);
        set_ex_normal_busy(0);

        set_postponed_split(5);
        assert_eq!(postponed_split(), 5);
        set_postponed_split(0);

        set_redraw_mode(true);
        assert!(redraw_mode());
        set_redraw_mode(false);

        set_reg_recording(b'a' as i32);
        assert_eq!(reg_recording(), b'a' as i32);
        set_reg_recording(0);

        set_motion_force(b'V' as i32);
        assert_eq!(motion_force(), b'V' as i32);
        set_motion_force(0);

        set_no_hlsearch(true);
        assert!(no_hlsearch());
        set_no_hlsearch(false);

        set_stop_insert_mode(true);
        assert!(stop_insert_mode());
        set_stop_insert_mode(false);

        set_cmd_silent(true);
        assert!(cmd_silent());
        set_cmd_silent(false);

        set_full_screen(true);
        assert!(full_screen());
        set_full_screen(false);

        set_no_smartcase(true);
        assert!(no_smartcase());
        set_no_smartcase(false);
    }

    #[test]
    fn pillar_a5_scalar_globals_roundtrip() {
        assert_eq!(dollar_vcol(), -1);
        set_dollar_vcol(10);
        assert_eq!(dollar_vcol(), 10);
        set_dollar_vcol(-1);

        assert_eq!(normal_sp(), -1);
        add_normal_sp(1);
        assert_eq!(normal_sp(), 0);
        set_normal_sp(-1);

        assert!(stdin_isatty());
        set_stdin_isatty(false);
        assert!(!stdin_isatty());
        set_stdin_isatty(true);

        set_embedded_mode(true);
        assert!(embedded_mode());
        set_embedded_mode(false);

        set_emsg_on_display(true);
        assert!(emsg_on_display());
        set_emsg_on_display(false);

        add_ex_nesting_level(2);
        assert_eq!(ex_nesting_level(), 2);
        add_ex_nesting_level(-2);

        set_headless_mode(true);
        assert!(headless_mode());
        set_headless_mode(false);

        set_ins_at_eol(true);
        assert!(ins_at_eol());
        set_ins_at_eol(false);

        set_msg_didany(true);
        assert!(msg_didany());
        set_msg_didany(false);

        set_msg_didout(true);
        assert!(msg_didout());
        set_msg_didout(false);

        set_msg_ext_skip_flush(true);
        assert!(msg_ext_skip_flush());
        set_msg_ext_skip_flush(false);

        set_old_indent(4);
        assert_eq!(old_indent(), 4);
        set_old_indent(0);

        add_replace_offset(3);
        assert_eq!(replace_offset(), 3);
        set_replace_offset(0);
    }

    #[test]
    fn pillar_a6_scalar_globals_roundtrip() {
        set_visual_reselect(1);
        assert_eq!(visual_reselect(), 1);
        set_visual_reselect(0);

        add_autocmd_no_enter(1);
        assert_eq!(autocmd_no_enter(), 1);
        add_autocmd_no_enter(-1);

        add_autocmd_no_leave(1);
        assert_eq!(autocmd_no_leave(), 1);
        add_autocmd_no_leave(-1);

        set_debug_mode(true);
        assert!(debug_mode());
        set_debug_mode(false);

        set_did_endif(true);
        assert!(did_endif());
        set_did_endif(false);

        add_expr_map_lock(1);
        assert_eq!(expr_map_lock(), 1);
        add_expr_map_lock(-1);

        set_g_do_tagpreview(12);
        assert_eq!(g_do_tagpreview(), 12);
        set_g_do_tagpreview(0);

        set_ignore_script(true);
        assert!(ignore_script());
        set_ignore_script(false);

        set_listcmd_busy(true);
        assert!(listcmd_busy());
        set_listcmd_busy(false);

        set_opcount(5);
        assert_eq!(opcount(), 5);
        set_opcount(0);

        set_reg_executing(b'q' as i32);
        assert_eq!(reg_executing(), b'q' as i32);
        set_reg_executing(0);

        set_skip_update_topline(true);
        assert!(skip_update_topline());
        set_skip_update_topline(false);

        set_stl_syntax(2);
        assert_eq!(stl_syntax(), 2);
        set_stl_syntax(0);

        add_vgetc_busy(1);
        assert_eq!(vgetc_busy(), 1);
        set_vgetc_busy(0);
    }

    #[test]
    fn pillar_a7_scalar_globals_roundtrip() {
        assert_eq!(diff_context(), 6);
        set_diff_context(3);
        assert_eq!(diff_context(), 3);
        set_diff_context(6);

        assert!(no_abbr());
        set_no_abbr(false);
        assert!(!no_abbr());
        set_no_abbr(true);

        assert!(stdout_isatty());
        set_stdout_isatty(false);
        assert!(!stdout_isatty());
        set_stdout_isatty(true);

        set_cmdline_was_last_drawn(true);
        assert!(cmdline_was_last_drawn());
        set_cmdline_was_last_drawn(false);

        set_didset_vim(true);
        assert!(didset_vim());
        set_didset_vim(false);

        set_didset_vimruntime(true);
        assert!(didset_vimruntime());
        set_didset_vimruntime(false);

        set_ex_no_reprint(true);
        assert!(ex_no_reprint());
        set_ex_no_reprint(false);

        set_info_message(true);
        assert!(info_message());
        set_info_message(false);

        set_may_garbage_collect(true);
        assert!(may_garbage_collect());
        set_may_garbage_collect(false);

        set_need_fileinfo(true);
        assert!(need_fileinfo());
        set_need_fileinfo(false);

        add_no_zero_mapping(1);
        assert_eq!(no_zero_mapping(), 1);
        add_no_zero_mapping(-1);

        set_readonlymode(true);
        assert!(readonlymode());
        set_readonlymode(false);

        set_sc_col(70);
        assert_eq!(sc_col(), 70);
        set_sc_col(0);

        set_swap_exists_did_quit(true);
        assert!(swap_exists_did_quit());
        set_swap_exists_did_quit(false);

        set_used_stdin(true);
        assert!(used_stdin());
        set_used_stdin(false);
    }

    #[test]
    fn pillar_a8_scalar_globals_roundtrip() {
        assert_eq!(debug_break_level(), -1);
        set_debug_break_level(2);
        assert_eq!(debug_break_level(), 2);
        set_debug_break_level(-1);

        assert!(need_highlight_changed());
        set_need_highlight_changed(false);
        assert!(!need_highlight_changed());
        set_need_highlight_changed(true);

        assert_eq!(ui_client_error_exit(), -1);
        set_ui_client_error_exit(1);
        assert_eq!(ui_client_error_exit(), 1);
        set_ui_client_error_exit(-1);

        set_autocmd_bufnr(42);
        assert_eq!(autocmd_bufnr(), 42);
        set_autocmd_bufnr(0);

        set_emsg_noredir(true);
        assert!(emsg_noredir());
        set_emsg_noredir(false);

        set_emsg_severe(1);
        assert_eq!(emsg_severe(), 1);
        set_emsg_severe(0);

        add_emsg_skip(1);
        assert_eq!(emsg_skip(), 1);
        add_emsg_skip(-1);
        assert_eq!(emsg_skip(), 0);

        set_mapped_ctrl_c(1);
        assert_eq!(mapped_ctrl_c(), 1);
        set_mapped_ctrl_c(0);

        set_msg_hist_off(true);
        assert!(msg_hist_off());
        set_msg_hist_off(false);

        set_msg_listdo_overwrite(1);
        assert_eq!(msg_listdo_overwrite(), 1);
        set_msg_listdo_overwrite(0);

        set_need_check_timestamps(true);
        assert!(need_check_timestamps());
        set_need_check_timestamps(false);

        set_restart_visual_select(1);
        assert_eq!(restart_visual_select(), 1);
        set_restart_visual_select(0);

        set_search_first_line(10);
        assert_eq!(search_first_line(), 10);
        set_search_first_line(0);

        set_ui_client_exit_status(2);
        assert_eq!(ui_client_exit_status(), 2);
        set_ui_client_exit_status(0);

        set_v_dying(1);
        assert_eq!(v_dying(), 1);
        set_v_dying(0);

        set_vgetc_char(b'x' as i32);
        assert_eq!(vgetc_char(), b'x' as i32);
        set_vgetc_char(0);

        set_vgetc_mod_mask(4);
        assert_eq!(vgetc_mod_mask(), 4);
        set_vgetc_mod_mask(0);

        set_want_garbage_collect(true);
        assert!(want_garbage_collect());
        set_want_garbage_collect(false);
    }

    #[test]
    fn pillar_a9_scalar_globals_roundtrip() {
        assert_eq!(diff_foldcolumn(), 2);
        set_diff_foldcolumn(4);
        assert_eq!(diff_foldcolumn(), 4);
        set_diff_foldcolumn(2);

        assert_eq!(g_min_log_level(), 3);
        set_g_min_log_level(1);
        assert_eq!(g_min_log_level(), 1);
        set_g_min_log_level(3);

        set_arg_had_last(true);
        assert!(arg_had_last());
        set_arg_had_last(false);

        set_autocmd_fname_full(1);
        assert_eq!(autocmd_fname_full(), 1);
        set_autocmd_fname_full(0);

        set_called_vim_beep(true);
        assert!(called_vim_beep());
        set_called_vim_beep(false);

        set_cterm_normal_bg_color(8);
        assert_eq!(cterm_normal_bg_color(), 8);
        set_cterm_normal_bg_color(0);

        set_cterm_normal_fg_color(7);
        assert_eq!(cterm_normal_fg_color(), 7);
        set_cterm_normal_fg_color(0);

        set_debug_did_msg(1);
        assert_eq!(debug_did_msg(), 1);
        set_debug_did_msg(0);

        set_did_outofmem_msg(true);
        assert!(did_outofmem_msg());
        set_did_outofmem_msg(false);

        set_did_syncbind(true);
        assert!(did_syncbind());
        set_did_syncbind(false);

        set_diff_need_scrollbind(true);
        assert!(diff_need_scrollbind());
        set_diff_need_scrollbind(false);

        set_ex_exitval(1);
        assert_eq!(ex_exitval(), 1);
        set_ex_exitval(0);

        set_force_restart_edit(b'i' as i32);
        assert_eq!(force_restart_edit(), b'i' as i32);
        set_force_restart_edit(0);

        set_g_tag_at_cursor(1);
        assert_eq!(g_tag_at_cursor(), 1);
        set_g_tag_at_cursor(0);

        set_no_check_timestamps(1);
        assert_eq!(no_check_timestamps(), 1);
        set_no_check_timestamps(0);

        set_pending_end_reg_executing(b'q' as i32);
        assert_eq!(pending_end_reg_executing(), b'q' as i32);
        set_pending_end_reg_executing(0);

        set_postponed_split_tab(2);
        assert_eq!(postponed_split_tab(), 2);
        set_postponed_split_tab(0);

        set_redir_reg(b'a' as i32);
        assert_eq!(redir_reg(), b'a' as i32);
        set_redir_reg(0);

        set_visual_select_exclu_adj(1);
        assert_eq!(visual_select_exclu_adj(), 1);
        set_visual_select_exclu_adj(0);

        set_visual_select_reg(b'"' as i32);
        assert_eq!(visual_select_reg(), b'"' as i32);
        set_visual_select_reg(0);
    }

    #[test]
    fn pillar_a10_scalar_globals_roundtrip() {
        set_edit_submode_highl(5);
        assert_eq!(edit_submode_highl(), 5);
        set_edit_submode_highl(0);

        set_include_link(1);
        assert_eq!(include_link(), 1);
        set_include_link(0);

        set_include_none(1);
        assert_eq!(include_none(), 1);
        set_include_none(0);

        set_keep_help_flag(true);
        assert!(keep_help_flag());
        set_keep_help_flag(false);

        set_maptick(42);
        assert_eq!(maptick(), 42);
        set_maptick(0);

        set_mouse_past_bottom(true);
        assert!(mouse_past_bottom());
        set_mouse_past_bottom(false);

        set_msg_ext_skip_verbose(true);
        assert!(msg_ext_skip_verbose());
        set_msg_ext_skip_verbose(false);

        set_msg_grid_scroll_discount(3);
        assert_eq!(msg_grid_scroll_discount(), 3);
        set_msg_grid_scroll_discount(0);

        set_msg_scrolled_at_flush(2);
        assert_eq!(msg_scrolled_at_flush(), 2);
        set_msg_scrolled_at_flush(0);

        set_msg_scrolled_ign(true);
        assert!(msg_scrolled_ign());
        set_msg_scrolled_ign(false);

        set_need_rethrow(true);
        assert!(need_rethrow());
        set_need_rethrow(false);

        set_pending_exmode_active(true);
        assert!(pending_exmode_active());
        set_pending_exmode_active(false);

        set_redir_vname(1);
        assert_eq!(redir_vname(), 1);
        set_redir_vname(0);

        set_redo_visual_busy(1);
        assert_eq!(redo_visual_busy(), 1);
        set_redo_visual_busy(0);

        set_resizing_screen(true);
        assert!(resizing_screen());
        set_resizing_screen(false);

        set_searchcmdlen(7);
        assert_eq!(searchcmdlen(), 7);
        set_searchcmdlen(0);

        set_skip_win_fix_scroll(true);
        assert!(skip_win_fix_scroll());
        set_skip_win_fix_scroll(false);

        set_typebuf_was_empty(1);
        assert_eq!(typebuf_was_empty(), 1);
        set_typebuf_was_empty(0);

        set_u_sync_once(2);
        assert_eq!(u_sync_once(), 2);
        set_u_sync_once(0);

        set_ui_client_attached(true);
        assert!(ui_client_attached());
        set_ui_client_attached(false);
    }

    #[test]
    fn pillar_a11_scalar_globals_roundtrip() {
        assert!(ctrl_c_interrupts());
        set_ctrl_c_interrupts(false);
        assert!(!ctrl_c_interrupts());
        set_ctrl_c_interrupts(true);

        assert_eq!(ns_hl_active(), 0);
        set_ns_hl_active(-1);
        assert_eq!(ns_hl_active(), -1);
        set_ns_hl_active(0);

        assert_eq!(ns_hl_fast(), -1);
        set_ns_hl_fast(4);
        assert_eq!(ns_hl_fast(), 4);
        set_ns_hl_fast(-1);

        assert_eq!(ns_hl_win(), -1);
        set_ns_hl_win(3);
        assert_eq!(ns_hl_win(), 3);
        set_ns_hl_win(-1);

        assert!(ui_refresh_cmdheight());
        set_ui_refresh_cmdheight(false);
        assert!(!ui_refresh_cmdheight());
        set_ui_refresh_cmdheight(true);

        set_did_emsg_syntax(true);
        assert!(did_emsg_syntax());
        set_did_emsg_syntax(false);

        set_did_source_packages(true);
        assert!(did_source_packages());
        set_did_source_packages(false);

        set_did_wait_return(true);
        assert!(did_wait_return());
        set_did_wait_return(false);

        set_keep_msg_hl_id(5);
        assert_eq!(keep_msg_hl_id(), 5);
        set_keep_msg_hl_id(0);

        set_max_alist_id(4);
        assert_eq!(max_alist_id(), 4);
        set_max_alist_id(0);

        set_msg_ext_overwrite(true);
        assert!(msg_ext_overwrite());
        set_msg_ext_overwrite(false);

        set_ns_hl_global(2);
        assert_eq!(ns_hl_global(), 2);
        set_ns_hl_global(0);

        set_provider_call_nesting(1);
        assert_eq!(provider_call_nesting(), 1);
        set_provider_call_nesting(0);

        set_resel_visual_line_count(10);
        assert_eq!(resel_visual_line_count(), 10);
        set_resel_visual_line_count(0);

        set_resel_visual_mode(b'v' as i32);
        assert_eq!(resel_visual_mode(), b'v' as i32);
        set_resel_visual_mode(0);

        set_resel_visual_vcol(8);
        assert_eq!(resel_visual_vcol(), 8);
        set_resel_visual_vcol(0);

        set_ru_col(60);
        assert_eq!(ru_col(), 60);
        set_ru_col(0);

        set_skip_win_fix_cursor(true);
        assert!(skip_win_fix_cursor());
        set_skip_win_fix_cursor(false);

        set_tabpage_move_disallowed(1);
        assert_eq!(tabpage_move_disallowed(), 1);
        set_tabpage_move_disallowed(0);

        set_vim_ignored(9);
        assert_eq!(vim_ignored(), 9);
        set_vim_ignored(0);
    }

    #[test]
    fn pillar_a12_scalar_globals_roundtrip() {
        assert_eq!(visual_mode(), b'v' as i32);
        set_visual_mode(b'V' as i32);
        assert_eq!(visual_mode(), b'V' as i32);
        set_visual_mode(b'v' as i32);

        let before_arena = arena_alloc_count();
        inc_arena_alloc_count();
        assert_eq!(arena_alloc_count(), before_arena.wrapping_add(1));

        add_called_emsg(2);
        assert_eq!(called_emsg(), 2);
        set_called_emsg(0);

        set_emsg_assert_fails_lnum(42);
        assert_eq!(emsg_assert_fails_lnum(), 42);
        set_emsg_assert_fails_lnum(0);

        set_grid_line_buf_size(128);
        assert_eq!(grid_line_buf_size(), 128);
        set_grid_line_buf_size(0);

        set_must_redraw(40);
        assert_eq!(must_redraw(), 40);
        set_must_redraw(0);

        let before_ts = tslua_query_parse_count();
        inc_tslua_query_parse_count();
        assert_eq!(tslua_query_parse_count(), before_ts.wrapping_add(1));
    }

    #[test]
    fn pillar_a13_scalar_globals_roundtrip() {
        assert_eq!(lines_left(), -1);
        set_lines_left(24);
        assert_eq!(lines_left(), 24);
        set_lines_left(-1);

        assert_eq!(need_maketitle(), 1);
        set_need_maketitle(0);
        assert_eq!(need_maketitle(), 0);
        set_need_maketitle(1);

        set_ai_col(4);
        assert_eq!(ai_col(), 4);
        set_ai_col(0);

        set_allbuf_lock(1);
        assert_eq!(allbuf_lock(), 1);
        set_allbuf_lock(0);

        set_cmdline_star(1);
        assert_eq!(cmdline_star(), 1);
        set_cmdline_star(0);

        set_cmdmsg_rl(true);
        assert!(cmdmsg_rl());
        set_cmdmsg_rl(false);

        set_curbuf_splice_pending(2);
        assert_eq!(curbuf_splice_pending(), 2);
        set_curbuf_splice_pending(0);

        set_end_comment_pending(b'/' as i32);
        assert_eq!(end_comment_pending(), b'/' as i32);
        set_end_comment_pending(0);

        set_highlight_match(1);
        assert_eq!(highlight_match(), 1);
        set_highlight_match(0);

        set_no_u_sync(1);
        assert_eq!(no_u_sync(), 1);
        set_no_u_sync(0);

        set_orig_line_count(100);
        assert_eq!(orig_line_count(), 100);
        set_orig_line_count(0);

        set_search_hl_has_cursor_lnum(5);
        assert_eq!(search_hl_has_cursor_lnum(), 5);
        set_search_hl_has_cursor_lnum(0);
    }

    #[test]
    fn pillar_a14_scalar_globals_roundtrip() {
        assert_eq!(search_last_line(), i32::MAX);
        set_search_last_line(50);
        assert_eq!(search_last_line(), 50);
        set_search_last_line(i32::MAX);

        set_autocmd_busy(1);
        assert_eq!(autocmd_busy(), 1);
        set_autocmd_busy(0);

        set_can_si(true);
        assert!(can_si());
        set_can_si(false);

        set_can_si_back(true);
        assert!(can_si_back());
        set_can_si_back(false);

        set_did_ai(true);
        assert!(did_ai());
        set_did_ai(false);

        set_did_si(true);
        assert!(did_si());
        set_did_si(false);

        set_inhibit_delete_count(1);
        assert_eq!(inhibit_delete_count(), 1);
        set_inhibit_delete_count(0);

        set_km_stopsel(true);
        assert!(km_stopsel());
        set_km_stopsel(false);

        set_magic_overruled(1);
        assert_eq!(magic_overruled(), 1);
        set_magic_overruled(0);

        set_ru_wid(20);
        assert_eq!(ru_wid(), 20);
        set_ru_wid(0);

        set_silent_mode(true);
        assert!(silent_mode());
        set_silent_mode(false);

        set_vr_lines_changed(3);
        assert_eq!(vr_lines_changed(), 3);
        set_vr_lines_changed(0);
    }

    #[test]
    fn pillar_a15_scalar_globals_roundtrip() {
        assert_eq!(save_p_ls(), -1);
        set_save_p_ls(2);
        assert_eq!(save_p_ls(), 2);
        set_save_p_ls(-1);

        assert_eq!(save_p_wmh(), -1);
        set_save_p_wmh(1);
        assert_eq!(save_p_wmh(), 1);
        set_save_p_wmh(-1);

        set_cmdwin_level(1);
        assert_eq!(cmdwin_level(), 1);
        set_cmdwin_level(0);

        set_global_busy(1);
        assert_eq!(global_busy(), 1);
        set_global_busy(0);

        set_msg_scroll(1);
        assert_eq!(msg_scroll(), 1);
        set_msg_scroll(0);

        set_redraw_cmdline(true);
        assert!(redraw_cmdline());
        set_redraw_cmdline(false);

        set_redrawing_cmdline(true);
        assert!(redrawing_cmdline());
        set_redrawing_cmdline(false);
    }

    #[test]
    fn pillar_a16_scalar_globals_roundtrip() {
        add_emsg_off(1);
        assert_eq!(emsg_off(), 1);
        add_emsg_off(-1);
        assert_eq!(emsg_off(), 0);

        set_msg_col(12);
        assert_eq!(msg_col(), 12);
        set_msg_col(0);

        add_msg_silent(1);
        assert_eq!(msg_silent(), 1);
        add_msg_silent(-1);
        assert_eq!(msg_silent(), 0);

        set_restart_edit(b'i' as i32);
        assert_eq!(restart_edit(), b'i' as i32);
        set_restart_edit(0);
    }

    #[test]
    fn pillar_a17_redraw_tabline_roundtrip() {
        set_redraw_tabline(true);
        assert!(redraw_tabline());
        set_redraw_tabline(false);
        assert!(!redraw_tabline());
    }

    #[test]
    fn msg_row_roundtrip() {
        let base = msg_row();
        set_msg_row(base + 7);
        assert_eq!(msg_row(), base + 7);
        set_msg_row(base);
        assert_eq!(msg_row(), base);
    }

    #[test]
    fn msg_scrolled_count_roundtrip() {
        let base = msg_scrolled();
        adjust_msg_scrolled(3);
        assert_eq!(msg_scrolled(), base + 3);
        set_msg_scrolled(0);
        assert_eq!(msg_scrolled(), 0);
        set_msg_scrolled(base);
    }

    #[test]
    fn no_wait_return_nesting_roundtrip() {
        let base = no_wait_return();
        adjust_no_wait_return(1);
        adjust_no_wait_return(1);
        assert_eq!(no_wait_return(), base + 2);
        adjust_no_wait_return(-2);
        assert_eq!(no_wait_return(), base);
        set_no_wait_return(5);
        assert_eq!(no_wait_return(), 5);
        set_no_wait_return(base);
    }

    #[test]
    fn need_wait_return_set_clear_roundtrip() {
        let base = need_wait_return();
        set_need_wait_return(true);
        assert!(need_wait_return());
        set_need_wait_return(false);
        assert!(!need_wait_return());
        set_need_wait_return(base);
    }

    #[test]
    fn force_abort_set_clear_roundtrip() {
        let base = force_abort();
        set_force_abort(true);
        assert!(force_abort());
        set_force_abort(false);
        assert!(!force_abort());
        set_force_abort(base);
    }

    #[test]
    fn did_emsg_roundtrip() {
        let base = did_emsg();
        set_did_emsg(base + 5);
        assert_eq!(did_emsg(), base + 5);
        adjust_did_emsg(-2);
        assert_eq!(did_emsg(), base + 3);
        assert_eq!(take_did_emsg(), base + 3);
        assert_eq!(did_emsg(), 0);
        set_did_emsg(base);
        assert_eq!(did_emsg(), base);
    }

    #[test]
    fn got_int_set_clear_roundtrip() {
        let base = got_int();
        set_got_int(true);
        assert!(got_int());
        assert!(take_got_int());
        assert!(!got_int());
        set_got_int(true);
        set_got_int(false);
        assert!(!got_int());
        set_got_int(base);
    }

    #[test]
    fn postponed_split_flags_roundtrip() {
        let base = postponed_split_flags();
        set_postponed_split_flags(base + 5);
        assert_eq!(postponed_split_flags(), base + 5);
        set_postponed_split_flags(base);
        assert_eq!(postponed_split_flags(), base);
    }

    #[test]
    fn emsg_silent_roundtrip() {
        let base = emsg_silent();
        set_emsg_silent(base + 5);
        assert_eq!(emsg_silent(), base + 5);
        adjust_emsg_silent(-2);
        assert_eq!(emsg_silent(), base + 3);
        set_emsg_silent(base);
        assert_eq!(emsg_silent(), base);
    }

    #[test]
    fn in_assert_fails_set_clear_roundtrip() {
        let base = in_assert_fails();
        set_in_assert_fails(true);
        assert!(in_assert_fails());
        set_in_assert_fails(false);
        assert!(!in_assert_fails());
        set_in_assert_fails(base);
    }

    #[test]
    fn need_clr_eos_set_clear_roundtrip() {
        let base = need_clr_eos();
        set_need_clr_eos(true);
        assert!(need_clr_eos());
        set_need_clr_eos(false);
        assert!(!need_clr_eos());
        set_need_clr_eos(base);
    }

    #[test]
    fn msg_nowait_set_clear_roundtrip() {
        let base = msg_nowait();
        set_msg_nowait(true);
        assert!(msg_nowait());
        set_msg_nowait(false);
        assert!(!msg_nowait());
        set_msg_nowait(base);
    }

    #[test]
    fn msg_no_more_set_clear_roundtrip() {
        let base = msg_no_more();
        set_msg_no_more(true);
        assert!(msg_no_more());
        set_msg_no_more(false);
        assert!(!msg_no_more());
        set_msg_no_more(base);
    }

    #[test]
    fn exec_from_reg_set_clear_roundtrip() {
        let base = exec_from_reg();
        set_exec_from_reg(true);
        assert!(exec_from_reg());
        set_exec_from_reg(false);
        assert!(!exec_from_reg());
        set_exec_from_reg(base);
    }

    #[test]
    fn check_cstack_set_clear_roundtrip() {
        let base = check_cstack();
        set_check_cstack(true);
        assert!(check_cstack());
        set_check_cstack(false);
        assert!(!check_cstack());
        set_check_cstack(base);
    }

    #[test]
    fn quit_more_set_clear_roundtrip() {
        let base = quit_more();
        set_quit_more(true);
        assert!(quit_more());
        set_quit_more(false);
        assert!(!quit_more());
        set_quit_more(base);
    }

    #[test]
    fn stderr_isatty_set_clear_roundtrip() {
        let base = stderr_isatty();
        set_stderr_isatty(true);
        assert!(stderr_isatty());
        set_stderr_isatty(false);
        assert!(!stderr_isatty());
        set_stderr_isatty(base);
    }

    #[test]
    fn recoverymode_set_clear_roundtrip() {
        let base = recoverymode();
        set_recoverymode(true);
        assert!(recoverymode());
        set_recoverymode(false);
        assert!(!recoverymode());
        set_recoverymode(base);
    }

    #[test]
    fn ui_client_forward_stdin_set_clear_roundtrip() {
        let base = ui_client_forward_stdin();
        set_ui_client_forward_stdin(true);
        assert!(ui_client_forward_stdin());
        set_ui_client_forward_stdin(false);
        assert!(!ui_client_forward_stdin());
        set_ui_client_forward_stdin(base);
    }

    #[test]
    fn did_check_timestamps_set_clear_roundtrip() {
        let base = did_check_timestamps();
        set_did_check_timestamps(true);
        assert!(did_check_timestamps());
        set_did_check_timestamps(false);
        assert!(!did_check_timestamps());
        set_did_check_timestamps(base);
    }

    #[test]
    fn bangredo_set_clear_roundtrip() {
        let base = bangredo();
        set_bangredo(true);
        assert!(bangredo());
        set_bangredo(false);
        assert!(!bangredo());
        set_bangredo(base);
    }

    #[test]
    fn typebuf_was_filled_set_clear_roundtrip() {
        let base = typebuf_was_filled();
        set_typebuf_was_filled(true);
        assert!(typebuf_was_filled());
        set_typebuf_was_filled(false);
        assert!(!typebuf_was_filled());
        set_typebuf_was_filled(base);
    }

    #[test]
    fn mouse_past_eol_set_clear_roundtrip() {
        let base = mouse_past_eol();
        set_mouse_past_eol(true);
        assert!(mouse_past_eol());
        set_mouse_past_eol(false);
        assert!(!mouse_past_eol());
        set_mouse_past_eol(base);
    }

    #[test]
    fn did_swapwrite_msg_set_clear_roundtrip() {
        let base = did_swapwrite_msg();
        set_did_swapwrite_msg(true);
        assert!(did_swapwrite_msg());
        set_did_swapwrite_msg(false);
        assert!(!did_swapwrite_msg());
        set_did_swapwrite_msg(base);
    }

    #[test]
    fn reg_recorded_roundtrip() {
        let base = reg_recorded();
        set_reg_recorded(base + 5);
        assert_eq!(reg_recorded(), base + 5);
        set_reg_recorded(base);
        assert_eq!(reg_recorded(), base);
    }

    #[test]
    fn km_startsel_set_clear_roundtrip() {
        let base = km_startsel();
        set_km_startsel(true);
        assert!(km_startsel());
        set_km_startsel(false);
        assert!(!km_startsel());
        set_km_startsel(base);
    }

    #[test]
    fn mouse_dragging_roundtrip() {
        let base = mouse_dragging();
        set_mouse_dragging(base + 5);
        assert_eq!(mouse_dragging(), base + 5);
        set_mouse_dragging(base);
        assert_eq!(mouse_dragging(), base);
    }

    #[test]
    fn visual_select_set_clear_roundtrip() {
        let base = visual_select();
        set_visual_select(true);
        assert!(visual_select());
        set_visual_select(false);
        assert!(!visual_select());
        set_visual_select(base);
    }

    #[test]
    fn virtual_op_roundtrip_and_replace() {
        let base = virtual_op();
        set_virtual_op(VirtualOp::On);
        assert_eq!(virtual_op(), VirtualOp::On);
        assert_eq!(replace_virtual_op(VirtualOp::Unset), VirtualOp::On);
        assert_eq!(virtual_op(), VirtualOp::Unset);
        assert_eq!(virtual_op().forced(), None);
        assert!(virtual_op().is_on());
        set_virtual_op(base);
    }

    #[test]
    fn finish_op_set_clear_roundtrip() {
        let base = finish_op();
        set_finish_op(true);
        assert!(finish_op());
        set_finish_op(false);
        assert!(!finish_op());
        assert!(!replace_finish_op(true));
        assert!(replace_finish_op(false));
        set_finish_op(base);
    }

    #[test]
    fn allow_keys_roundtrip() {
        let base = allow_keys();
        set_allow_keys(base + 5);
        assert_eq!(allow_keys(), base + 5);
        adjust_allow_keys(-2);
        assert_eq!(allow_keys(), base + 3);
        set_allow_keys(base);
        assert_eq!(allow_keys(), base);
    }

    #[test]
    fn t_colors_roundtrip() {
        let base = t_colors();
        set_t_colors(base + 5);
        assert_eq!(t_colors(), base + 5);
        set_t_colors(base);
        assert_eq!(t_colors(), base);
    }

    #[test]
    fn key_typed_set_clear_roundtrip() {
        let base = key_typed();
        set_key_typed(true);
        assert!(key_typed());
        set_key_typed(false);
        assert!(!key_typed());
        set_key_typed(base);
    }

    #[test]
    fn cmdline_row_roundtrip() {
        let base = cmdline_row();
        set_cmdline_row(base + 5);
        assert_eq!(cmdline_row(), base + 5);
        adjust_cmdline_row(-2);
        assert_eq!(cmdline_row(), base + 3);
        set_cmdline_row(base);
        assert_eq!(cmdline_row(), base);
    }

    #[test]
    fn secure_roundtrip() {
        let base = secure();
        set_secure(base + 5);
        assert_eq!(secure(), base + 5);
        set_secure(base);
        assert_eq!(secure(), base);
    }

    #[test]
    fn sandbox_roundtrip() {
        let base = sandbox();
        set_sandbox(base + 5);
        assert_eq!(sandbox(), base + 5);
        adjust_sandbox(-2);
        assert_eq!(sandbox(), base + 3);
        set_sandbox(base);
        assert_eq!(sandbox(), base);
    }

    #[test]
    fn exiting_set_clear_roundtrip() {
        let base = exiting();
        set_exiting(true);
        assert!(exiting());
        set_exiting(false);
        assert!(!exiting());
        set_exiting(base);
    }

    #[test]
    fn garbage_collect_at_exit_set_clear_roundtrip() {
        let base = garbage_collect_at_exit();
        set_garbage_collect_at_exit(true);
        assert!(garbage_collect_at_exit());
        set_garbage_collect_at_exit(false);
        assert!(!garbage_collect_at_exit());
        set_garbage_collect_at_exit(base);
    }

    #[test]
    fn msg_did_scroll_set_clear_roundtrip() {
        let base = msg_did_scroll();
        set_msg_did_scroll(true);
        assert!(msg_did_scroll());
        set_msg_did_scroll(false);
        assert!(!msg_did_scroll());
        set_msg_did_scroll(base);
    }

    #[test]
    fn must_redraw_pum_set_clear_roundtrip() {
        let base = must_redraw_pum();
        set_must_redraw_pum(true);
        assert!(must_redraw_pum());
        set_must_redraw_pum(false);
        assert!(!must_redraw_pum());
        set_must_redraw_pum(base);
    }

    #[test]
    fn need_diff_redraw_set_clear_roundtrip() {
        let base = need_diff_redraw();
        set_need_diff_redraw(true);
        assert!(need_diff_redraw());
        set_need_diff_redraw(false);
        assert!(!need_diff_redraw());
        set_need_diff_redraw(base);
    }

    #[test]
    fn redir_off_set_clear_roundtrip() {
        let base = redir_off();
        set_redir_off(true);
        assert!(redir_off());
        set_redir_off(false);
        assert!(!redir_off());
        set_redir_off(base);
    }

    #[test]
    fn nvim_testing_set_clear_roundtrip() {
        let base = nvim_testing();
        set_nvim_testing(true);
        assert!(nvim_testing());
        set_nvim_testing(false);
        assert!(!nvim_testing());
        set_nvim_testing(base);
    }

    #[test]
    fn suppress_errthrow_set_clear_roundtrip() {
        let base = suppress_errthrow();
        set_suppress_errthrow(true);
        assert!(suppress_errthrow());
        set_suppress_errthrow(false);
        assert!(!suppress_errthrow());
        set_suppress_errthrow(base);
    }

    #[test]
    fn wild_menu_showing_roundtrip() {
        let base = wild_menu_showing();
        set_wild_menu_showing(base + 5);
        assert_eq!(wild_menu_showing(), base + 5);
        set_wild_menu_showing(base);
        assert_eq!(wild_menu_showing(), base);
    }

    #[test]
    fn redraw_not_allowed_set_clear_roundtrip() {
        let base = redraw_not_allowed();
        set_redraw_not_allowed(true);
        assert!(redraw_not_allowed());
        set_redraw_not_allowed(false);
        assert!(!redraw_not_allowed());
        set_redraw_not_allowed(base);
    }

    #[test]
    fn visual_active_set_clear_roundtrip() {
        let base = visual_active();
        set_visual_active(true);
        assert!(visual_active());
        set_visual_active(false);
        assert!(!visual_active());
        set_visual_active(base);
    }

    #[test]
    fn starting_roundtrip() {
        let base = starting();
        set_starting(base + 5);
        assert_eq!(starting(), base + 5);
        set_starting(base);
        assert_eq!(starting(), base);
    }

    #[test]
    fn ui_event_ns_id_roundtrip() {
        let base = ui_event_ns_id();
        set_ui_event_ns_id(base.wrapping_add(7));
        assert_eq!(ui_event_ns_id(), base.wrapping_add(7));
        set_ui_event_ns_id(base);
        assert_eq!(ui_event_ns_id(), base);
    }

    #[test]
    fn spell_redraw_lnum_roundtrip() {
        let base = spell_redraw_lnum();
        set_spell_redraw_lnum(base + 5);
        assert_eq!(spell_redraw_lnum(), base + 5);
        set_spell_redraw_lnum(base);
        assert_eq!(spell_redraw_lnum(), base);
    }

    #[test]
    fn repeat_luaref_defaults_to_noref() {
        let base = repeat_luaref();
        set_repeat_luaref(42);
        assert_eq!(repeat_luaref(), 42);
        set_repeat_luaref(base);
        assert_eq!(repeat_luaref(), base);
    }

    #[test]
    fn current_ui_roundtrip() {
        let base = current_ui();
        set_current_ui(7);
        assert_eq!(current_ui(), 7);
        set_current_ui(base);
        assert_eq!(current_ui(), base);
    }

    #[test]
    fn nlua_disable_preload_set_clear_roundtrip() {
        let base = nlua_disable_preload();
        set_nlua_disable_preload(true);
        assert!(nlua_disable_preload());
        set_nlua_disable_preload(false);
        assert!(!nlua_disable_preload());
        set_nlua_disable_preload(base);
    }

    #[test]
    fn position_cell_get_set_update() {
        let cell = PositionCell::new();
        let zero = cell.get();
        assert_eq!((zero.line, zero.col, zero.extra), (0, 0, 0));
        cell.set(Position {
            line: 3,
            col: 7,
            extra: 1,
        });
        cell.update(|p| p.col -= 2);
        let pos = cell.get();
        assert_eq!((pos.line, pos.col, pos.extra), (3, 5, 1));
    }

    #[test]
    fn msg_grid_pos_roundtrip() {
        let base = msg_grid_pos();
        set_msg_grid_pos(base + 5);
        assert_eq!(msg_grid_pos(), base + 5);
        set_msg_grid_pos(base);
        assert_eq!(msg_grid_pos(), base);
    }

    #[test]
    fn did_throw_set_clear_roundtrip() {
        let base = did_throw();
        set_did_throw(true);
        assert!(did_throw());
        set_did_throw(false);
        assert!(!did_throw());
        set_did_throw(base);
    }

    #[test]
    fn trylevel_save_restore_roundtrip() {
        let base = trylevel();
        set_trylevel(base + 3);
        assert_eq!(trylevel(), base + 3);
        set_trylevel(0);
        assert_eq!(trylevel(), 0);
        set_trylevel(base);
        assert_eq!(trylevel(), base);
    }

    #[test]
    fn redrawing_disabled_nesting_roundtrip() {
        let base = redrawing_disabled();
        adjust_redrawing_disabled(1);
        adjust_redrawing_disabled(1);
        assert_eq!(redrawing_disabled(), base + 2);
        adjust_redrawing_disabled(-2);
        assert_eq!(redrawing_disabled(), base);
        set_redrawing_disabled(7);
        assert_eq!(redrawing_disabled(), 7);
        set_redrawing_disabled(base);
    }

    #[test]
    fn pillar_a18_scalar_globals_roundtrip() {
        assert_eq!(normal_fg(), -1);
        set_normal_fg(0x112233);
        assert_eq!(normal_fg(), 0x112233);
        set_normal_fg(-1);

        assert_eq!(normal_bg(), -1);
        set_normal_bg(0x445566);
        assert_eq!(normal_bg(), 0x445566);
        set_normal_bg(-1);

        assert_eq!(include_default(), 0);
        set_include_default(1);
        assert_eq!(include_default(), 1);
        set_include_default(0);

        assert!(did_cursorhold());
        set_did_cursorhold(false);
        assert!(!did_cursorhold());
        set_did_cursorhold(true);

        assert_eq!(ui_client_channel_id(), 0);
        set_ui_client_channel_id(42);
        assert_eq!(ui_client_channel_id(), 42);
        set_ui_client_channel_id(0);
    }
}
