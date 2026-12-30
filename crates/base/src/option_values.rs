//! Typed storage of the global option values.
//!
//! nvim keeps each global value in a C variable (`p_ai`, `p_hls`, ...) and the `options[]`
//! table points at it through `void *var`. Here every variable is a static of its value
//! type, named after the option, so readers take a `bool` instead of casting an address.
//! The generated table (`core/build_codegen/options.rs`) derives its pointer from
//! `as_ptr()`; that is the only place that needs the address of an option by index.

use core::ffi::CStr;
use std::sync::atomic::{AtomicI32, AtomicI64, Ordering};

use crate::typed_refs::{LiveWindow, win};

pub use crate::option_text::{
    LentText, OptionBytes, OptionText, OptionTextRef, OverriddenOption, StringOption,
};

/// Global value of a boolean option: C `int p_xx`, zero is off.
///
/// `repr(transparent)` over an `i32`-sized atomic because the option setters still write
/// through the table's address with C's `int` layout.
#[repr(transparent)]
pub struct BoolOption(AtomicI32);

impl BoolOption {
    /// An option that is off until `set_init_1` applies the defaults.
    pub const fn new() -> Self {
        Self::with_value(0)
    }

    /// An option that starts with a value, as the defaults do.
    pub(crate) const fn with_value(value: i32) -> Self {
        Self(AtomicI32::new(value))
    }

    /// 1 for on, 0 for off, -1 for the local value of an option that uses its global value.
    #[inline]
    pub fn tri_state(&self) -> i32 {
        self.0.load(Ordering::Relaxed).clamp(-1, 1)
    }

    /// Store what [`BoolOption::tri_state`] reads.
    #[inline]
    pub fn set_tri_state(&self, value: i32) {
        self.0.store(value, Ordering::Relaxed);
    }

    /// Whether the option is on.
    #[inline]
    pub fn get(&self) -> bool {
        self.0.load(Ordering::Relaxed) != 0
    }

    /// Turn the option on or off without running its `did_set` callback.
    #[inline]
    pub fn set(&self, on: bool) {
        self.0.store(i32::from(on), Ordering::Relaxed);
    }

    /// Set the option and return the previous value, for a save and restore around a call.
    #[inline]
    pub fn replace(&self, on: bool) -> bool {
        self.0.swap(i32::from(on), Ordering::Relaxed) != 0
    }

    /// Keep the current value and put it back when the returned guard is dropped.
    #[must_use = "the value is restored as soon as the guard is dropped"]
    pub fn restore_on_drop(&'static self) -> RestoreBool {
        RestoreBool {
            option: self,
            saved: self.get(),
        }
    }

    /// Address of the value for the `options[]` table and the option copy tables.
    #[inline]
    pub const fn as_ptr(&self) -> *mut i32 {
        self.0.as_ptr()
    }
}

/// Restores a [`BoolOption`] to the value it had in [`BoolOption::restore_on_drop`].
pub struct RestoreBool {
    option: &'static BoolOption,
    saved: bool,
}

impl Drop for RestoreBool {
    fn drop(&mut self) {
        self.option.set(self.saved);
    }
}

impl Default for BoolOption {
    fn default() -> Self {
        Self::new()
    }
}

/// Global value of a number option: C `OptInt p_xx`, 64 bits for every number option.
///
/// `repr(transparent)` for the same reason as [`BoolOption`]. The setters check the range
/// (`E487` and friends) before they store; nothing here clamps.
#[repr(transparent)]
pub struct NumberOption(AtomicI64);

impl NumberOption {
    /// An option that is zero until `set_init_1` applies the defaults.
    pub const fn new() -> Self {
        Self::with_value(0)
    }

    /// An option that starts with a value, as the defaults do.
    pub(crate) const fn with_value(value: i64) -> Self {
        Self(AtomicI64::new(value))
    }

    /// Current value.
    #[inline]
    pub fn get(&self) -> i64 {
        self.0.load(Ordering::Relaxed)
    }

    /// Replace the value without running its `did_set` callback.
    #[inline]
    pub fn set(&self, value: i64) {
        self.0.store(value, Ordering::Relaxed);
    }

    /// Set the option and return the previous value, for a save and restore around a call.
    #[inline]
    pub fn replace(&self, value: i64) -> i64 {
        self.0.swap(value, Ordering::Relaxed)
    }

    /// Address of the value for the `options[]` table and the option copy tables.
    #[inline]
    pub const fn as_ptr(&self) -> *mut i64 {
        self.0.as_ptr()
    }
}

impl Default for NumberOption {
    fn default() -> Self {
        Self::new()
    }
}

/// Global `'allowrevins'` (`p_ari`).
pub static ALLOWREVINS: BoolOption = BoolOption::new();
/// Global `'arabicshape'` (`p_arshape`).
pub static ARABICSHAPE: BoolOption = BoolOption::new();
/// Global `'autochdir'` (`p_acd`).
pub static AUTOCHDIR: BoolOption = BoolOption::new();
/// Global `'autocomplete'` (`p_ac`).
pub static AUTOCOMPLETE: BoolOption = BoolOption::new();
/// Global `'autoindent'` (`p_ai`).
pub static AUTOINDENT: BoolOption = BoolOption::new();
/// Global `'autoread'` (`p_ar`).
pub static AUTOREAD: BoolOption = BoolOption::new();
/// Global `'autowrite'` (`p_aw`).
pub static AUTOWRITE: BoolOption = BoolOption::new();
/// Global `'autowriteall'` (`p_awa`).
pub static AUTOWRITEALL: BoolOption = BoolOption::new();
/// Global `'backup'` (`p_bk`).
pub static BACKUP: BoolOption = BoolOption::new();
/// Global `'binary'` (`p_bin`).
pub static BINARY: BoolOption = BoolOption::new();
/// Global `'bomb'` (`p_bomb`).
pub static BOMB: BoolOption = BoolOption::new();
/// Global `'buflisted'` (`p_bl`).
pub static BUFLISTED: BoolOption = BoolOption::new();
/// Global `'cdhome'` (`p_cdh`).
pub static CDHOME: BoolOption = BoolOption::new();
/// Global `'cindent'` (`p_cin`).
pub static CINDENT: BoolOption = BoolOption::new();
/// Global `'confirm'` (`p_confirm`).
pub static CONFIRM: BoolOption = BoolOption::new();
/// Global `'copyindent'` (`p_ci`).
pub static COPYINDENT: BoolOption = BoolOption::new();
/// Global `'delcombine'` (`p_deco`).
pub static DELCOMBINE: BoolOption = BoolOption::new();
/// Global `'digraph'` (`p_dg`).
pub static DIGRAPH: BoolOption = BoolOption::new();
/// Global `'emoji'` (`p_emoji`).
pub static EMOJI: BoolOption = BoolOption::new();
/// Global `'endoffile'` (`p_eof`).
pub static ENDOFFILE: BoolOption = BoolOption::new();
/// Global `'endofline'` (`p_eol`).
pub static ENDOFLINE: BoolOption = BoolOption::new();
/// Global `'equalalways'` (`p_ea`).
pub static EQUALALWAYS: BoolOption = BoolOption::new();
/// Global `'errorbells'` (`p_eb`).
pub static ERRORBELLS: BoolOption = BoolOption::new();
/// Global `'expandtab'` (`p_et`).
pub static EXPANDTAB: BoolOption = BoolOption::new();
/// Global `'exrc'` (`p_exrc`).
pub static EXRC: BoolOption = BoolOption::new();
/// Global `'fileignorecase'` (`p_fic`).
pub static FILEIGNORECASE: BoolOption = BoolOption::new();
/// Global `'fixendofline'` (`p_fixeol`).
pub static FIXENDOFLINE: BoolOption = BoolOption::new();
/// Global `'fsync'` (`p_fs`).
pub static FSYNC: BoolOption = BoolOption::new();
/// Global `'gdefault'` (`p_gd`).
pub static GDEFAULT: BoolOption = BoolOption::new();
/// Global `'hidden'` (`p_hid`).
pub static HIDDEN: BoolOption = BoolOption::new();
/// Global `'hlsearch'` (`p_hls`).
pub static HLSEARCH: BoolOption = BoolOption::new();
/// Global `'icon'` (`p_icon`).
pub static ICON: BoolOption = BoolOption::new();
/// Global `'ignorecase'` (`p_ic`).
pub static IGNORECASE: BoolOption = BoolOption::new();
/// Global `'incsearch'` (`p_is`).
pub static INCSEARCH: BoolOption = BoolOption::new();
/// Global `'infercase'` (`p_inf`).
pub static INFERCASE: BoolOption = BoolOption::new();
/// Global `'joinspaces'` (`p_js`).
pub static JOINSPACES: BoolOption = BoolOption::new();
/// Global `'langnoremap'` (`p_lnr`).
pub static LANGNOREMAP: BoolOption = BoolOption::new();
/// Global `'langremap'` (`p_lrm`).
pub static LANGREMAP: BoolOption = BoolOption::new();
/// Global `'lazyredraw'` (`p_lz`).
pub static LAZYREDRAW: BoolOption = BoolOption::new();
/// Global `'lisp'` (`p_lisp`).
pub static LISP: BoolOption = BoolOption::new();
/// Global `'loadplugins'` (`p_lpl`).
pub static LOADPLUGINS: BoolOption = BoolOption::new();
/// Global `'magic'` (`p_magic`).
pub static MAGIC: BoolOption = BoolOption::new();
/// Global `'modeline'` (`p_ml`).
pub static MODELINE: BoolOption = BoolOption::new();
/// Global `'modelineexpr'` (`p_mle`).
pub static MODELINEEXPR: BoolOption = BoolOption::new();
/// Global `'modifiable'` (`p_ma`).
pub static MODIFIABLE: BoolOption = BoolOption::new();
/// Global `'modified'` (`p_mod`).
pub static MODIFIED: BoolOption = BoolOption::new();
/// Global `'more'` (`p_more`).
pub static MORE: BoolOption = BoolOption::new();
/// Global `'mousefocus'` (`p_mousef`).
pub static MOUSEFOCUS: BoolOption = BoolOption::new();
/// Global `'mousehide'` (`p_mh`).
pub static MOUSEHIDE: BoolOption = BoolOption::new();
/// Global `'mousemoveevent'` (`p_mousemev`).
pub static MOUSEMOVEEVENT: BoolOption = BoolOption::new();
/// Global `'paste'` (`p_paste`).
pub static PASTE: BoolOption = BoolOption::new();
/// Global `'preserveindent'` (`p_pi`).
pub static PRESERVEINDENT: BoolOption = BoolOption::new();
/// Global `'readonly'` (`p_ro`).
pub static READONLY: BoolOption = BoolOption::new();
/// Global `'revins'` (`p_ri`).
pub static REVINS: BoolOption = BoolOption::new();
/// Global `'ruler'` (`p_ru`).
pub static RULER: BoolOption = BoolOption::new();
/// Global `'secure'` (`p_secure`).
pub static SECURE: BoolOption = BoolOption::new();
/// Global `'shelltemp'` (`p_stmp`).
pub static SHELLTEMP: BoolOption = BoolOption::new();
/// Global `'shiftround'` (`p_sr`).
pub static SHIFTROUND: BoolOption = BoolOption::new();
/// Global `'showcmd'` (`p_sc`).
pub static SHOWCMD: BoolOption = BoolOption::new();
/// Global `'showfulltag'` (`p_sft`).
pub static SHOWFULLTAG: BoolOption = BoolOption::new();
/// Global `'showmatch'` (`p_sm`).
pub static SHOWMATCH: BoolOption = BoolOption::new();
/// Global `'showmode'` (`p_smd`).
pub static SHOWMODE: BoolOption = BoolOption::new();
/// Global `'smartcase'` (`p_scs`).
pub static SMARTCASE: BoolOption = BoolOption::new();
/// Global `'smartindent'` (`p_si`).
pub static SMARTINDENT: BoolOption = BoolOption::new();
/// Global `'smarttab'` (`p_sta`).
pub static SMARTTAB: BoolOption = BoolOption::new();
/// Global `'splitbelow'` (`p_sb`).
pub static SPLITBELOW: BoolOption = BoolOption::new();
/// Global `'splitright'` (`p_spr`).
pub static SPLITRIGHT: BoolOption = BoolOption::new();
/// Global `'startofline'` (`p_sol`).
pub static STARTOFLINE: BoolOption = BoolOption::new();
/// Global `'swapfile'` (`p_swf`).
pub static SWAPFILE: BoolOption = BoolOption::new();
/// Global `'tagbsearch'` (`p_tbs`).
pub static TAGBSEARCH: BoolOption = BoolOption::new();
/// Global `'tagrelative'` (`p_tr`).
pub static TAGRELATIVE: BoolOption = BoolOption::new();
/// Global `'tagstack'` (`p_tgst`).
pub static TAGSTACK: BoolOption = BoolOption::new();
/// Global `'termbidi'` (`p_tbidi`).
pub static TERMBIDI: BoolOption = BoolOption::new();
/// Global `'termguicolors'` (`p_tgc`).
pub static TERMGUICOLORS: BoolOption = BoolOption::new();
/// Global `'termsync'` (`p_termsync`).
pub static TERMSYNC: BoolOption = BoolOption::new();
/// Global `'tildeop'` (`p_to`).
pub static TILDEOP: BoolOption = BoolOption::new();
/// Global `'timeout'` (`p_timeout`).
pub static TIMEOUT: BoolOption = BoolOption::new();
/// Global `'title'` (`p_title`).
pub static TITLE: BoolOption = BoolOption::new();
/// Global `'ttimeout'` (`p_ttimeout`).
pub static TTIMEOUT: BoolOption = BoolOption::new();
/// Global `'ttyfast'` (`p_tf`).
pub static TTYFAST: BoolOption = BoolOption::new();
/// Global `'undofile'` (`p_udf`).
pub static UNDOFILE: BoolOption = BoolOption::new();
/// Global `'visualbell'` (`p_vb`).
pub static VISUALBELL: BoolOption = BoolOption::new();
/// Global `'warn'` (`p_warn`).
pub static WARN: BoolOption = BoolOption::new();
/// Global `'wildignorecase'` (`p_wic`).
pub static WILDIGNORECASE: BoolOption = BoolOption::new();
/// Global `'wildmenu'` (`p_wmnu`).
pub static WILDMENU: BoolOption = BoolOption::new();
/// Global `'wrapscan'` (`p_ws`).
pub static WRAPSCAN: BoolOption = BoolOption::new();
/// Global `'write'` (`p_write`).
pub static WRITE: BoolOption = BoolOption::new();
/// Global `'writeany'` (`p_wa`).
pub static WRITEANY: BoolOption = BoolOption::new();
/// Global `'writebackup'` (`p_wb`).
pub static WRITEBACKUP: BoolOption = BoolOption::new();

/// Global `'autocompletedelay'` (`p_acl`).
pub static AUTOCOMPLETEDELAY: NumberOption = NumberOption::new();
/// Global `'autocompletetimeout'` (`p_act`).
pub static AUTOCOMPLETETIMEOUT: NumberOption = NumberOption::new();
/// Global `'busy'` (`p_busy`).
pub static BUSY: NumberOption = NumberOption::new();
/// Global `'channel'` (`p_channel`).
pub static CHANNEL: NumberOption = NumberOption::new();
/// Global `'chistory'` (`p_chi`).
pub static CHISTORY: NumberOption = NumberOption::new();
/// Global `'cmdheight'` (`p_ch`).
pub static CMDHEIGHT: NumberOption = NumberOption::new();
/// Global `'cmdwinheight'` (`p_cwh`).
pub static CMDWINHEIGHT: NumberOption = NumberOption::new();
/// Global `'columns'` (`p_columns`).
pub static COLUMNS: NumberOption = NumberOption::new();
/// Global `'completetimeout'` (`p_cto`).
pub static COMPLETETIMEOUT: NumberOption = NumberOption::new();
/// Global `'foldlevelstart'` (`p_fdls`).
pub static FOLDLEVELSTART: NumberOption = NumberOption::new();
/// Global `'helpheight'` (`p_hh`).
pub static HELPHEIGHT: NumberOption = NumberOption::new();
/// Global `'history'` (`p_hi`).
pub static HISTORY: NumberOption = NumberOption::new();
/// Global `'iminsert'` (`p_iminsert`).
pub static IMINSERT: NumberOption = NumberOption::new();
/// Global `'imsearch'` (`p_imsearch`).
pub static IMSEARCH: NumberOption = NumberOption::new();
/// Global `'laststatus'` (`p_ls`).
pub static LASTSTATUS: NumberOption = NumberOption::new();
/// Global `'lines'` (`p_lines`).
pub static LINES: NumberOption = NumberOption::new();
/// Global `'linespace'` (`p_linespace`).
pub static LINESPACE: NumberOption = NumberOption::new();
/// Global `'matchtime'` (`p_mat`).
pub static MATCHTIME: NumberOption = NumberOption::new();
/// Global `'maxcombine'` (`p_mco`).
pub static MAXCOMBINE: NumberOption = NumberOption::new();
/// Global `'maxfuncdepth'` (`p_mfd`).
pub static MAXFUNCDEPTH: NumberOption = NumberOption::new();
/// Global `'maxmapdepth'` (`p_mmd`).
pub static MAXMAPDEPTH: NumberOption = NumberOption::new();
/// Global `'maxmempattern'` (`p_mmp`).
pub static MAXMEMPATTERN: NumberOption = NumberOption::new();
/// Global `'maxsearchcount'` (`p_msc`).
pub static MAXSEARCHCOUNT: NumberOption = NumberOption::new();
/// Global `'menuitems'` (`p_mis`).
pub static MENUITEMS: NumberOption = NumberOption::new();
/// Global `'modelines'` (`p_mls`).
pub static MODELINES: NumberOption = NumberOption::new();
/// Global `'mousetime'` (`p_mouset`).
pub static MOUSETIME: NumberOption = NumberOption::new();
/// Global `'previewheight'` (`p_pvh`).
pub static PREVIEWHEIGHT: NumberOption = NumberOption::new();
/// Global `'pumblend'` (`p_pb`).
pub static PUMBLEND: NumberOption = NumberOption::new();
/// Global `'pumheight'` (`p_ph`).
pub static PUMHEIGHT: NumberOption = NumberOption::new();
/// Global `'pummaxwidth'` (`p_pmw`).
pub static PUMMAXWIDTH: NumberOption = NumberOption::new();
/// Global `'pumwidth'` (`p_pw`).
pub static PUMWIDTH: NumberOption = NumberOption::new();
/// Global `'pyxversion'` (`p_pyx`).
pub static PYXVERSION: NumberOption = NumberOption::new();
/// Global `'redrawtime'` (`p_rdt`).
pub static REDRAWTIME: NumberOption = NumberOption::new();
/// Global `'regexpengine'` (`p_re`).
pub static REGEXPENGINE: NumberOption = NumberOption::new();
/// Global `'report'` (`p_report`).
pub static REPORT: NumberOption = NumberOption::new();
/// Global `'scrollback'` (`p_scbk`).
pub static SCROLLBACK: NumberOption = NumberOption::new();
/// Global `'scrolljump'` (`p_sj`).
pub static SCROLLJUMP: NumberOption = NumberOption::new();
/// Global `'scrolloff'` (`p_so`).
pub static SCROLLOFF: NumberOption = NumberOption::new();
/// Global `'shiftwidth'` (`p_sw`).
pub static SHIFTWIDTH: NumberOption = NumberOption::new();
/// Global `'showtabline'` (`p_stal`).
pub static SHOWTABLINE: NumberOption = NumberOption::new();
/// Global `'sidescroll'` (`p_ss`).
pub static SIDESCROLL: NumberOption = NumberOption::new();
/// Global `'sidescrolloff'` (`p_siso`).
pub static SIDESCROLLOFF: NumberOption = NumberOption::new();
/// Global `'softtabstop'` (`p_sts`).
pub static SOFTTABSTOP: NumberOption = NumberOption::new();
/// Global `'synmaxcol'` (`p_smc`).
pub static SYNMAXCOL: NumberOption = NumberOption::new();
/// Global `'tabpagemax'` (`p_tpm`).
pub static TABPAGEMAX: NumberOption = NumberOption::new();
/// Global `'tabstop'` (`p_ts`).
pub static TABSTOP: NumberOption = NumberOption::new();
/// Global `'taglength'` (`p_tl`).
pub static TAGLENGTH: NumberOption = NumberOption::new();
/// Global `'textwidth'` (`p_tw`).
pub static TEXTWIDTH: NumberOption = NumberOption::new();
/// Global `'timeoutlen'` (`p_tm`).
pub static TIMEOUTLEN: NumberOption = NumberOption::new();
/// Global `'titlelen'` (`p_titlelen`).
pub static TITLELEN: NumberOption = NumberOption::new();
/// Global `'ttimeoutlen'` (`p_ttm`).
pub static TTIMEOUTLEN: NumberOption = NumberOption::new();
/// Global `'undolevels'` (`p_ul`).
pub static UNDOLEVELS: NumberOption = NumberOption::new();
/// Global `'undoreload'` (`p_ur`).
pub static UNDORELOAD: NumberOption = NumberOption::new();
/// Global `'updatecount'` (`p_uc`).
pub static UPDATECOUNT: NumberOption = NumberOption::new();
/// Global `'updatetime'` (`p_ut`).
pub static UPDATETIME: NumberOption = NumberOption::new();
/// Global `'verbose'` (`p_verbose`).
pub static VERBOSE: NumberOption = NumberOption::new();
/// Global `'wildchar'` (`p_wc`).
pub static WILDCHAR: NumberOption = NumberOption::new();
/// Global `'wildcharm'` (`p_wcm`).
pub static WILDCHARM: NumberOption = NumberOption::new();
/// Global `'window'` (`p_window`).
pub static WINDOW: NumberOption = NumberOption::new();
/// Global `'winheight'` (`p_wh`).
pub static WINHEIGHT: NumberOption = NumberOption::new();
/// Global `'winminheight'` (`p_wmh`).
pub static WINMINHEIGHT: NumberOption = NumberOption::new();
/// Global `'winminwidth'` (`p_wmw`).
pub static WINMINWIDTH: NumberOption = NumberOption::new();
/// Global `'winwidth'` (`p_wiw`).
pub static WINWIDTH: NumberOption = NumberOption::new();
/// Global `'wrapmargin'` (`p_wm`).
pub static WRAPMARGIN: NumberOption = NumberOption::new();
/// Global `'writedelay'` (`p_wd`).
pub static WRITEDELAY: NumberOption = NumberOption::new();

/// Global `'ambiwidth'` (`p_ambw`).
pub static AMBIWIDTH: StringOption = StringOption::new();
/// Global `'background'` (`p_bg`).
pub static BACKGROUND: StringOption = StringOption::new();
/// Global `'backspace'` (`p_bs`).
pub static BACKSPACE: StringOption = StringOption::new();
/// Global `'backupcopy'` (`p_bkc`).
pub static BACKUPCOPY: StringOption = StringOption::new();
/// Global `'backupdir'` (`p_bdir`).
pub static BACKUPDIR: StringOption = StringOption::new();
/// Global `'backupext'` (`p_bex`).
pub static BACKUPEXT: StringOption = StringOption::new();
/// Global `'backupskip'` (`p_bsk`).
pub static BACKUPSKIP: StringOption = StringOption::new();
/// Global `'belloff'` (`p_bo`).
pub static BELLOFF: StringOption = StringOption::new();
/// Global `'breakat'` (`p_breakat`).
pub static BREAKAT: StringOption = StringOption::new();
/// Global `'bufhidden'` (`p_bh`).
pub static BUFHIDDEN: StringOption = StringOption::new();
/// Global `'buftype'` (`p_bt`).
pub static BUFTYPE: StringOption = StringOption::new();
/// Global `'casemap'` (`p_cmp`).
pub static CASEMAP: StringOption = StringOption::new();
/// Global `'cdpath'` (`p_cdpath`).
pub static CDPATH: StringOption = StringOption::new();
/// Global `'cedit'` (`p_cedit`).
pub static CEDIT: StringOption = StringOption::new();
/// Global `'charconvert'` (`p_ccv`).
pub static CHARCONVERT: StringOption = StringOption::new();
/// Global `'cinkeys'` (`p_cink`).
pub static CINKEYS: StringOption = StringOption::new();
/// Global `'cinoptions'` (`p_cino`).
pub static CINOPTIONS: StringOption = StringOption::new();
/// Global `'cinscopedecls'` (`p_cinsd`).
pub static CINSCOPEDECLS: StringOption = StringOption::new();
/// Global `'cinwords'` (`p_cinw`).
pub static CINWORDS: StringOption = StringOption::new();
/// Global `'clipboard'` (`p_cb`).
pub static CLIPBOARD: StringOption = StringOption::new();
/// Global `'comments'` (`p_com`).
pub static COMMENTS: StringOption = StringOption::new();
/// Global `'commentstring'` (`p_cms`).
pub static COMMENTSTRING: StringOption = StringOption::new();
/// Global `'complete'` (`p_cpt`).
pub static COMPLETE: StringOption = StringOption::new();
/// Global `'completefunc'` (`p_cfu`).
pub static COMPLETEFUNC: StringOption = StringOption::new();
/// Global `'completeitemalign'` (`p_cia`).
pub static COMPLETEITEMALIGN: StringOption = StringOption::new();
/// Global `'completeopt'` (`p_cot`).
pub static COMPLETEOPT: StringOption = StringOption::new();
/// Global `'cpoptions'` (`p_cpo`).
pub static CPOPTIONS: StringOption = StringOption::new();
/// Global `'debug'` (`p_debug`).
pub static DEBUG: StringOption = StringOption::new();
/// Global `'define'` (`p_def`).
pub static DEFINE: StringOption = StringOption::new();
/// Global `'dictionary'` (`p_dict`).
pub static DICTIONARY: StringOption = StringOption::new();
/// Global `'diffanchors'` (`p_dia`).
pub static DIFFANCHORS: StringOption = StringOption::new();
/// Global `'diffexpr'` (`p_dex`).
pub static DIFFEXPR: StringOption = StringOption::new();
/// Global `'diffopt'` (`p_dip`).
pub static DIFFOPT: StringOption = StringOption::new();
/// Global `'directory'` (`p_dir`).
pub static DIRECTORY: StringOption = StringOption::new();
/// Global `'display'` (`p_dy`).
pub static DISPLAY: StringOption = StringOption::new();
/// Global `'eadirection'` (`p_ead`).
pub static EADIRECTION: StringOption = StringOption::new();
/// Global `'encoding'` (`p_enc`).
pub static ENCODING: StringOption = StringOption::new();
/// Global `'equalprg'` (`p_ep`).
pub static EQUALPRG: StringOption = StringOption::new();
/// Global `'errorfile'` (`p_ef`).
pub static ERRORFILE: StringOption = StringOption::new();
/// Global `'errorformat'` (`p_efm`).
pub static ERRORFORMAT: StringOption = StringOption::new();
/// Global `'eventignore'` (`p_ei`).
pub static EVENTIGNORE: StringOption = StringOption::new();
/// Global `'fileencoding'` (`p_fenc`).
pub static FILEENCODING: StringOption = StringOption::new();
/// Global `'fileencodings'` (`p_fencs`).
pub static FILEENCODINGS: StringOption = StringOption::new();
/// Global `'fileformat'` (`p_ff`).
pub static FILEFORMAT: StringOption = StringOption::new();
/// Global `'fileformats'` (`p_ffs`).
pub static FILEFORMATS: StringOption = StringOption::new();
/// Global `'filetype'` (`p_ft`).
pub static FILETYPE: StringOption = StringOption::new();
/// Global `'fillchars'` (`p_fcs`).
pub static FILLCHARS: StringOption = StringOption::new();
/// Global `'findfunc'` (`p_ffu`).
pub static FINDFUNC: StringOption = StringOption::new();
/// Global `'foldclose'` (`p_fcl`).
pub static FOLDCLOSE: StringOption = StringOption::new();
/// Global `'foldopen'` (`p_fdo`).
pub static FOLDOPEN: StringOption = StringOption::new();
/// Global `'formatexpr'` (`p_fex`).
pub static FORMATEXPR: StringOption = StringOption::new();
/// Global `'formatlistpat'` (`p_flp`).
pub static FORMATLISTPAT: StringOption = StringOption::new();
/// Global `'formatoptions'` (`p_fo`).
pub static FORMATOPTIONS: StringOption = StringOption::new();
/// Global `'formatprg'` (`p_fp`).
pub static FORMATPRG: StringOption = StringOption::new();
/// Global `'grepformat'` (`p_gefm`).
pub static GREPFORMAT: StringOption = StringOption::new();
/// Global `'grepprg'` (`p_gp`).
pub static GREPPRG: StringOption = StringOption::new();
/// Global `'guicursor'` (`p_guicursor`).
pub static GUICURSOR: StringOption = StringOption::new();
/// Global `'guifont'` (`p_guifont`).
pub static GUIFONT: StringOption = StringOption::new();
/// Global `'guifontwide'` (`p_guifontwide`).
pub static GUIFONTWIDE: StringOption = StringOption::new();
/// Global `'helpfile'` (`p_hf`).
pub static HELPFILE: StringOption = StringOption::new();
/// Global `'helplang'` (`p_hlg`).
pub static HELPLANG: StringOption = StringOption::new();
/// Global `'highlight'` (`p_hl`).
pub static HIGHLIGHT: StringOption = StringOption::new();
/// Global `'iconstring'` (`p_iconstring`).
pub static ICONSTRING: StringOption = StringOption::new();
/// Global `'inccommand'` (`p_icm`).
pub static INCCOMMAND: StringOption = StringOption::new();
/// Global `'include'` (`p_inc`).
pub static INCLUDE: StringOption = StringOption::new();
/// Global `'includeexpr'` (`p_inex`).
pub static INCLUDEEXPR: StringOption = StringOption::new();
/// Global `'indentexpr'` (`p_inde`).
pub static INDENTEXPR: StringOption = StringOption::new();
/// Global `'indentkeys'` (`p_indk`).
pub static INDENTKEYS: StringOption = StringOption::new();
/// Global `'isfname'` (`p_isf`).
pub static ISFNAME: StringOption = StringOption::new();
/// Global `'isident'` (`p_isi`).
pub static ISIDENT: StringOption = StringOption::new();
/// Global `'iskeyword'` (`p_isk`).
pub static ISKEYWORD: StringOption = StringOption::new();
/// Global `'isprint'` (`p_isp`).
pub static ISPRINT: StringOption = StringOption::new();
/// Global `'jumpoptions'` (`p_jop`).
pub static JUMPOPTIONS: StringOption = StringOption::new();
/// Global `'keymap'` (`p_keymap`).
pub static KEYMAP: StringOption = StringOption::new();
/// Global `'keymodel'` (`p_km`).
pub static KEYMODEL: StringOption = StringOption::new();
/// Global `'keywordprg'` (`p_kp`).
pub static KEYWORDPRG: StringOption = StringOption::new();
/// Global `'langmap'` (`p_langmap`).
pub static LANGMAP: StringOption = StringOption::new();
/// Global `'langmenu'` (`p_lm`).
pub static LANGMENU: StringOption = StringOption::new();
/// Global `'lispoptions'` (`p_lop`).
pub static LISPOPTIONS: StringOption = StringOption::new();
/// Global `'lispwords'` (`p_lispwords`).
pub static LISPWORDS: StringOption = StringOption::new();
/// Global `'listchars'` (`p_lcs`).
pub static LISTCHARS: StringOption = StringOption::new();
/// Global `'makeef'` (`p_mef`).
pub static MAKEEF: StringOption = StringOption::new();
/// Global `'makeencoding'` (`p_menc`).
pub static MAKEENCODING: StringOption = StringOption::new();
/// Global `'makeprg'` (`p_mp`).
pub static MAKEPRG: StringOption = StringOption::new();
/// Global `'matchpairs'` (`p_mps`).
pub static MATCHPAIRS: StringOption = StringOption::new();
/// Global `'messagesopt'` (`p_mopt`).
pub static MESSAGESOPT: StringOption = StringOption::new();
/// Global `'mkspellmem'` (`p_msm`).
pub static MKSPELLMEM: StringOption = StringOption::new();
/// Global `'mouse'` (`p_mouse`).
pub static MOUSE: StringOption = StringOption::new();
/// Global `'mousemodel'` (`p_mousem`).
pub static MOUSEMODEL: StringOption = StringOption::new();
/// Global `'mousescroll'` (`p_mousescroll`).
pub static MOUSESCROLL: StringOption = StringOption::new();
/// Global `'nrformats'` (`p_nf`).
pub static NRFORMATS: StringOption = StringOption::new();
/// Global `'omnifunc'` (`p_ofu`).
pub static OMNIFUNC: StringOption = StringOption::new();
/// Global `'operatorfunc'` (`p_opfunc`).
pub static OPERATORFUNC: StringOption = StringOption::new();
/// Global `'packpath'` (`p_pp`).
pub static PACKPATH: StringOption = StringOption::new();
/// Global `'paragraphs'` (`p_para`).
pub static PARAGRAPHS: StringOption = StringOption::new();
/// Global `'patchexpr'` (`p_pex`).
pub static PATCHEXPR: StringOption = StringOption::new();
/// Global `'patchmode'` (`p_pm`).
pub static PATCHMODE: StringOption = StringOption::new();
/// Global `'path'` (`p_path`).
pub static PATH: StringOption = StringOption::new();
/// Global `'pumborder'` (`p_pumborder`).
pub static PUMBORDER: StringOption = StringOption::new();
/// Global `'quickfixtextfunc'` (`p_qftf`).
pub static QUICKFIXTEXTFUNC: StringOption = StringOption::new();
/// Global `'quoteescape'` (`p_qe`).
pub static QUOTEESCAPE: StringOption = StringOption::new();
/// Global `'redrawdebug'` (`p_rdb`).
pub static REDRAWDEBUG: StringOption = StringOption::new();
/// Global `'rulerformat'` (`p_ruf`).
pub static RULERFORMAT: StringOption = StringOption::new();
/// Global `'runtimepath'` (`p_rtp`).
pub static RUNTIMEPATH: StringOption = StringOption::new();
/// Global `'scrollopt'` (`p_sbo`).
pub static SCROLLOPT: StringOption = StringOption::new();
/// Global `'sections'` (`p_sections`).
pub static SECTIONS: StringOption = StringOption::new();
/// Global `'selection'` (`p_sel`).
pub static SELECTION: StringOption = StringOption::new();
/// Global `'selectmode'` (`p_slm`).
pub static SELECTMODE: StringOption = StringOption::new();
/// Global `'sessionoptions'` (`p_ssop`).
pub static SESSIONOPTIONS: StringOption = StringOption::new();
/// Global `'shada'` (`p_shada`).
pub static SHADA: StringOption = StringOption::new();
/// Global `'shadafile'` (`p_shadafile`).
pub static SHADAFILE: StringOption = StringOption::new();
/// Global `'shell'` (`p_sh`).
pub static SHELL: StringOption = StringOption::new();
/// Global `'shellcmdflag'` (`p_shcf`).
pub static SHELLCMDFLAG: StringOption = StringOption::new();
/// Global `'shellpipe'` (`p_sp`).
pub static SHELLPIPE: StringOption = StringOption::new();
/// Global `'shellquote'` (`p_shq`).
pub static SHELLQUOTE: StringOption = StringOption::new();
/// Global `'shellredir'` (`p_srr`).
pub static SHELLREDIR: StringOption = StringOption::new();
/// Global `'shellxescape'` (`p_sxe`).
pub static SHELLXESCAPE: StringOption = StringOption::new();
/// Global `'shellxquote'` (`p_sxq`).
pub static SHELLXQUOTE: StringOption = StringOption::new();
/// Global `'shortmess'` (`p_shm`).
pub static SHORTMESS: StringOption = StringOption::new();

/// Whether `'shortmess'` shortens the messages of `flag`, itself or as one of the four that `a`
/// stands for: C `shortmess()`.
#[inline]
pub fn shortmess(flag: u8) -> bool {
    SHORTMESS.has_flag(flag)
        || (matches!(flag, b'r' | b'm' | b'l' | b'w') && SHORTMESS.has_flag(b'a'))
}

/// Global `'showbreak'` (`p_sbr`).
pub static SHOWBREAK: StringOption = StringOption::new();

/// Whether wrapped lines of `window` start with a text: C `*get_showbreak_value(wp) != NUL`.
#[inline]
pub fn has_showbreak(window: LiveWindow<'_>) -> bool {
    match window.first_byte(win::SHOWBREAK) {
        0 => SHOWBREAK.first_byte() != 0,
        b'N' => window.read_cstr_bytes(win::SHOWBREAK) != b"NONE",
        _ => true,
    }
}

/// Call `read` with the text in front of the wrapped lines of `window`, which is the global
/// value unless the window has its own: C `get_showbreak_value()`.
#[inline]
pub fn with_showbreak<R>(window: LiveWindow<'_>, read: impl FnOnce(&CStr) -> R) -> R {
    if window.first_byte(win::SHOWBREAK) == 0 {
        return read(&SHOWBREAK.read());
    }
    match window.read_cstr(win::SHOWBREAK).unwrap_or_default() {
        local if local == c"NONE" => read(c""),
        local => read(&local),
    }
}

/// Global `'showcmdloc'` (`p_sloc`).
pub static SHOWCMDLOC: StringOption = StringOption::new();
/// Global `'spellcapcheck'` (`p_spc`).
pub static SPELLCAPCHECK: StringOption = StringOption::new();
/// Global `'spellfile'` (`p_spf`).
pub static SPELLFILE: StringOption = StringOption::new();
/// Global `'spelllang'` (`p_spl`).
pub static SPELLLANG: StringOption = StringOption::new();
/// Global `'spelloptions'` (`p_spo`).
pub static SPELLOPTIONS: StringOption = StringOption::new();
/// Global `'spellsuggest'` (`p_sps`).
pub static SPELLSUGGEST: StringOption = StringOption::new();
/// Global `'splitkeep'` (`p_spk`).
pub static SPLITKEEP: StringOption = StringOption::new();
/// Global `'statusline'` (`p_stl`).
pub static STATUSLINE: StringOption = StringOption::new();
/// Global `'suffixes'` (`p_su`).
pub static SUFFIXES: StringOption = StringOption::new();
/// Global `'suffixesadd'` (`p_sua`).
pub static SUFFIXESADD: StringOption = StringOption::new();
/// Global `'switchbuf'` (`p_swb`).
pub static SWITCHBUF: StringOption = StringOption::new();
/// Global `'syntax'` (`p_syn`).
pub static SYNTAX: StringOption = StringOption::new();
/// Global `'tabclose'` (`p_tcl`).
pub static TABCLOSE: StringOption = StringOption::new();
/// Global `'tabline'` (`p_tal`).
pub static TABLINE: StringOption = StringOption::new();
/// Global `'tagcase'` (`p_tc`).
pub static TAGCASE: StringOption = StringOption::new();
/// Global `'tagfunc'` (`p_tfu`).
pub static TAGFUNC: StringOption = StringOption::new();
/// Global `'tags'` (`p_tags`).
pub static TAGS: StringOption = StringOption::new();
/// Global `'termpastefilter'` (`p_tpf`).
pub static TERMPASTEFILTER: StringOption = StringOption::new();
/// Global `'thesaurus'` (`p_tsr`).
pub static THESAURUS: StringOption = StringOption::new();
/// Global `'thesaurusfunc'` (`p_tsrfu`).
pub static THESAURUSFUNC: StringOption = StringOption::new();
/// Global `'titleold'` (`p_titleold`).
pub static TITLEOLD: StringOption = StringOption::new();
/// Global `'titlestring'` (`p_titlestring`).
pub static TITLESTRING: StringOption = StringOption::new();
/// Global `'undodir'` (`p_udir`).
pub static UNDODIR: StringOption = StringOption::new();
/// Global `'varsofttabstop'` (`p_vsts`).
pub static VARSOFTTABSTOP: StringOption = StringOption::new();
/// Global `'vartabstop'` (`p_vts`).
pub static VARTABSTOP: StringOption = StringOption::new();
/// Global `'verbosefile'` (`p_vfile`).
pub static VERBOSEFILE: StringOption = StringOption::new();
/// Global `'viewdir'` (`p_vdir`).
pub static VIEWDIR: StringOption = StringOption::new();
/// Global `'viewoptions'` (`p_vop`).
pub static VIEWOPTIONS: StringOption = StringOption::new();
/// Global `'virtualedit'` (`p_ve`).
pub static VIRTUALEDIT: StringOption = StringOption::new();
/// Global `'whichwrap'` (`p_ww`).
pub static WHICHWRAP: StringOption = StringOption::new();
/// Global `'wildignore'` (`p_wig`).
pub static WILDIGNORE: StringOption = StringOption::new();
/// Global `'wildmode'` (`p_wim`).
pub static WILDMODE: StringOption = StringOption::new();
/// Global `'wildoptions'` (`p_wop`).
pub static WILDOPTIONS: StringOption = StringOption::new();
/// Global `'winaltkeys'` (`p_wak`).
pub static WINALTKEYS: StringOption = StringOption::new();
/// Global `'winbar'` (`p_wbr`).
pub static WINBAR: StringOption = StringOption::new();
/// Global `'winborder'` (`p_winborder`).
pub static WINBORDER: StringOption = StringOption::new();
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bool_option_set_and_replace() {
        let option = BoolOption::new();
        assert!(!option.get());
        option.set(true);
        assert!(option.get());
        assert!(option.replace(false));
        assert!(!option.replace(true));
        assert!(option.get());
    }

    #[test]
    fn bool_option_has_the_layout_of_a_c_int() {
        assert_eq!(size_of::<BoolOption>(), size_of::<i32>());
        assert_eq!(align_of::<BoolOption>(), align_of::<i32>());
    }
}
