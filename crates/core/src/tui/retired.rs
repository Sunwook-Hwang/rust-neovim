//! Direct C entry points, private `TUIData`/`TermInput` layout, and host structs for retired `tui/tui.c`.
use super::{
    Modes, Tui,
    attrs::{self, Attrs},
    device::{self, Device},
    life::{self, Life},
    output::{self, Output},
    p_ttimeout, p_ttm,
    profile::Profile,
    render::{
        Render,
        events::{self, Layout as GridEventsLayout},
    },
    startup::{self, Startup},
    style::{self, Style},
    uv_run, uv_strerror, uv_write,
};
use crate::{
    decoration::{ApiArray, ApiObject, ApiString},
    event::rstream_host,
    highlight::HlAttrs,
    maps::Set,
};
use core::{
    ffi::c_void,
    mem::{MaybeUninit, offset_of, size_of},
    ptr,
};
use std::sync::OnceLock;

const OUTBUF_SIZE: usize = 0xffff;
const KEY_BUFFER_SIZE: usize = 0x1000;
const DFLT_ROWS: i32 = 24;
const DFLT_COLS: i32 = 80;
const STDOUT_FILENO: i32 = 1;

#[cfg(unix)]
const UV_EINTR: i32 = -4;
#[cfg(windows)]
const UV_EINTR: i32 = -4071;

#[cfg(unix)]
const SIGWINCH: i32 = 28;
#[cfg(windows)]
const SIGWINCH: i32 = 0;

#[cfg(target_os = "macos")]
const SIGSTOP: i32 = 17;
#[cfg(all(unix, not(target_os = "macos")))]
const SIGSTOP: i32 = 19;
#[cfg(windows)]
const SIGSTOP: i32 = 0;

const K_TERM_CARRIAGE_RETURN: i32 = 0;
const K_TERM_CHANGE_SCROLL_REGION: i32 = 1;
const K_TERM_CLEAR_SCREEN: i32 = 2;
const K_TERM_CLR_EOL: i32 = 3;
const K_TERM_CLR_EOS: i32 = 4;
const K_TERM_CURSOR_ADDRESS: i32 = 5;
const K_TERM_CURSOR_DOWN: i32 = 6;
const K_TERM_CURSOR_INVISIBLE: i32 = 7;
const K_TERM_CURSOR_LEFT: i32 = 8;
const K_TERM_CURSOR_HOME: i32 = 9;
const K_TERM_CURSOR_NORMAL: i32 = 10;
const K_TERM_CURSOR_UP: i32 = 11;
const K_TERM_CURSOR_RIGHT: i32 = 12;
const K_TERM_DELETE_LINE: i32 = 13;
const K_TERM_ENTER_BLINK_MODE: i32 = 14;
const K_TERM_ENTER_BOLD_MODE: i32 = 15;
const K_TERM_ENTER_CA_MODE: i32 = 16;
const K_TERM_ENTER_DIM_MODE: i32 = 17;
const K_TERM_ENTER_ITALICS_MODE: i32 = 18;
const K_TERM_ENTER_REVERSE_MODE: i32 = 19;
const K_TERM_ENTER_SECURE_MODE: i32 = 20;
const K_TERM_ENTER_STANDOUT_MODE: i32 = 21;
const K_TERM_ENTER_UNDERLINE_MODE: i32 = 22;
const K_TERM_ERASE_CHARS: i32 = 23;
const K_TERM_EXIT_ATTRIBUTE_MODE: i32 = 24;
const K_TERM_EXIT_CA_MODE: i32 = 25;
const K_TERM_FROM_STATUS_LINE: i32 = 26;
const K_TERM_INSERT_LINE: i32 = 27;
const K_TERM_KEYPAD_LOCAL: i32 = 28;
const K_TERM_KEYPAD_XMIT: i32 = 29;
const K_TERM_PARM_DELETE_LINE: i32 = 30;
const K_TERM_PARM_DOWN_CURSOR: i32 = 31;
const K_TERM_PARM_INSERT_LINE: i32 = 32;
const K_TERM_PARM_LEFT_CURSOR: i32 = 33;
const K_TERM_PARM_RIGHT_CURSOR: i32 = 34;
const K_TERM_PARM_UP_CURSOR: i32 = 35;
const K_TERM_SET_A_BACKGROUND: i32 = 36;
const K_TERM_SET_A_FOREGROUND: i32 = 37;
const K_TERM_SET_ATTRIBUTES: i32 = 38;
const K_TERM_SET_LR_MARGIN: i32 = 39;
const K_TERM_TO_STATUS_LINE: i32 = 40;
const K_TERM_RESET_CURSOR_STYLE: i32 = 41;
const K_TERM_SET_CURSOR_STYLE: i32 = 42;
const K_TERM_ENTER_STRIKETHROUGH_MODE: i32 = 43;
const K_TERM_SET_RGB_FOREGROUND: i32 = 44;
const K_TERM_SET_RGB_BACKGROUND: i32 = 45;
const K_TERM_SET_CURSOR_COLOR: i32 = 46;
const K_TERM_RESET_CURSOR_COLOR: i32 = 47;
const K_TERM_SET_UNDERLINE_STYLE: i32 = 48;
const K_TERM_COUNT: i32 = 49;

const TERMINFO_ENTRY_SIZE: usize = 1168;
const TERMINFO_OFF_HAS_RGB: usize = 1;
const TERMINFO_OFF_LINES: usize = 8;
const TERMINFO_OFF_COLS: usize = 12;
const TERMINFO_OFF_DEFS: usize = 16;

#[repr(C)]
struct TermInput {
    in_fd: i32,
    paste: i8,
    key_encoding: i32,
    ttimeout: bool,
    ttimeoutlen: i64,
    tk: *mut c_void,
    tk_ti_hook_fn: *mut c_void,
    bg_query_timer: [u64; 40],
    timer_handle: [u64; 40],
    loop_: *mut c_void,
    read_stream: [u64; 128],
    key_buffer: [u8; KEY_BUFFER_SIZE],
    key_buffer_len: usize,
    tui_data: *mut c_void,
    primary_device_attr_cb: *mut c_void,
}

#[repr(C)]
struct TuiData {
    loop_: *mut c_void,
    winch_handle: [u64; 40],
    startup_delay_timer: [u64; 40],
    attrs: [u64; 3], // kvec_t(HlAttrs)
    print_attr_id: i32,
    input: TermInput,
    grid: [u64; 4], // UGrid
    term: *mut u8,
    ti: [u64; TERMINFO_ENTRY_SIZE / 8],
    ti_arena: [u64; 4], // Arena
    terminfo_found_in_db: bool,
    screen_or_tmux: bool,
    rgb: bool,
    width: i32,
    height: i32,
    row: i32,
    col: i32,
    out_fd: i32,
    out_isatty: bool,
    is_starting: bool,
    stopped: bool,
    can_change_scroll_region: bool,
    can_set_lr_margin: bool,
    can_scroll: bool,
    can_erase_chars: bool,
    immediate_wrap_after_last_column: bool,
    bce: bool,
    can_clear_attr: bool,
    can_resize_screen: bool,
    can_set_title: bool,
    can_set_underline_color: bool,
    has_left_and_right_margin_mode: bool,
    has_sync_mode: bool,
    is_invisible: bool,
    want_invisible: bool,
    busy: bool,
    set_cursor_color_as_str: bool,
    cursor_has_color: bool,
    resize_events_enabled: bool,
    title_enabled: bool,
    mouse_enabled: bool,
    mouse_enabled_save: bool,
    mouse_move_enabled: bool,
    sync_output: bool,
    set_default_colors: bool,
    default_attr: bool,
    showing_mode: i32,
    mode_grapheme_clusters: bool,
    mode_resize_events: bool,
    mode_theme_updates: bool,
    pending_resize_events: i32,
    verbose: i64,
    url: i32,
    clear_attrs: HlAttrs,
    cursor_shapes: [crate::cursor::shape::Entry; 18],
    invalid_regions: [u64; 3], // kvec_t(Rect)
    urlbuf: [u64; 3],          // StringBuilder
    screenshot: *mut c_void,
    ext_enable_focus_reporting: *const u8,
    ext_disable_focus_reporting: *const u8,
    ext_reset_scroll_region: *const u8,
    ext_enter_altfont_mode: *const u8,
    output_handle: [u64; 96],
    write_loop: [u64; 192],
    buf_to_flush: *mut u8,
    bufpos: usize,
    buf: [u8; OUTBUF_SIZE],
}

#[repr(C)]
pub struct TInputLayout {
    paste: usize,
    tk: usize,
    key_buffer: usize,
    key_buffer_len: usize,
    key_buffer_size: usize,
    initial_buffer_size: usize,
    tui: usize,
    primary_cb: usize,
    key_encoding: usize,
    bg_timer: usize,
    in_fd: usize,
    timeout: usize,
    timeoutlen: usize,
    hook: usize,
    timer: usize,
    loop_: usize,
    stream: usize,
    ttimeout_opt: *const i32,
    ttm_opt: *const i64,
}
unsafe impl Sync for TInputLayout {}

#[repr(C)]
#[cfg(unix)]
pub(super) struct UvBuf {
    base: *mut u8,
    len: usize,
}

#[repr(C)]
#[cfg(windows)]
pub(super) struct UvBuf {
    len: u32,
    base: *mut u8,
}

#[unsafe(no_mangle)]
pub static reovim_tinput_layout: TInputLayout = TInputLayout {
    paste: offset_of!(TermInput, paste),
    tk: offset_of!(TermInput, tk),
    key_buffer: offset_of!(TermInput, key_buffer),
    key_buffer_len: offset_of!(TermInput, key_buffer_len),
    key_buffer_size: KEY_BUFFER_SIZE,
    initial_buffer_size: 256,
    tui: offset_of!(TermInput, tui_data),
    primary_cb: offset_of!(TermInput, primary_device_attr_cb),
    key_encoding: offset_of!(TermInput, key_encoding),
    bg_timer: offset_of!(TermInput, bg_query_timer),
    in_fd: offset_of!(TermInput, in_fd),
    timeout: offset_of!(TermInput, ttimeout),
    timeoutlen: offset_of!(TermInput, ttimeoutlen),
    hook: offset_of!(TermInput, tk_ti_hook_fn),
    timer: offset_of!(TermInput, timer_handle),
    loop_: offset_of!(TermInput, loop_),
    stream: offset_of!(TermInput, read_stream),
    ttimeout_opt: &raw const p_ttimeout,
    ttm_opt: &raw const p_ttm,
};

static mut TUI_URLS: MaybeUninit<Set> = MaybeUninit::zeroed();

pub(super) fn urls() -> *mut Set {
    (&raw mut TUI_URLS).cast()
}

pub(super) unsafe fn read_erase(input: Tui) -> i32 {
    #[cfg(unix)]
    unsafe {
        use super::tcgetattr;
        let fd = *input.byte_add(offset_of!(TermInput, in_fd)).cast::<i32>();
        let mut buf = [0u8; 128];
        if tcgetattr(fd, buf.as_mut_ptr().cast()) != -1 {
            #[cfg(target_os = "macos")]
            const VERASE_OFF: usize = 32 + 3;
            #[cfg(not(target_os = "macos"))]
            const VERASE_OFF: usize = 17 + 2;
            return i32::from(buf[VERASE_OFF]);
        }
        -1
    }
    #[cfg(not(unix))]
    {
        let _ = input;
        -1
    }
}

pub(super) unsafe fn tui_write(tui: Tui, parts: *const ApiString, count: u32, caller: *const u8) {
    unsafe {
        let mut req = [0u64; 40];
        let mut bufs = [
            UvBuf {
                base: ptr::null_mut(),
                len: 0,
            },
            UvBuf {
                base: ptr::null_mut(),
                len: 0,
            },
            UvBuf {
                base: ptr::null_mut(),
                len: 0,
            },
        ];
        let n = (count as usize).min(3);
        for (slot, i) in bufs.iter_mut().zip(0..n) {
            let p = *parts.add(i);
            slot.base = p.data;
            #[cfg(unix)]
            {
                slot.len = p.size;
            }
            #[cfg(windows)]
            {
                slot.len = p.size as u32;
            }
        }
        let ret = uv_write(
            req.as_mut_ptr().cast(),
            tui.byte_add(offset_of!(TuiData, output_handle)),
            bufs.as_ptr(),
            n as u32,
            ptr::null(),
        );
        if ret != 0 {
            let err = core::ffi::CStr::from_ptr(uv_strerror(ret).cast()).to_string_lossy();
            let caller_c = core::ffi::CStr::from_ptr(caller.cast());
            crate::logging::log_fmt(
                0,
                ptr::null(),
                caller_c,
                line!(),
                true,
                format_args!("uv_write failed: {err}"),
            );
        }
        uv_run(tui.byte_add(offset_of!(TuiData, write_loop)), 0);
    }
}

unsafe impl Send for Modes {}
unsafe impl Sync for Modes {}
unsafe impl Send for Attrs {}
unsafe impl Sync for Attrs {}
unsafe impl Send for Device {}
unsafe impl Sync for Device {}
unsafe impl Send for Life {}
unsafe impl Sync for Life {}
unsafe impl Send for Output {}
unsafe impl Sync for Output {}
unsafe impl Send for Profile {}
unsafe impl Sync for Profile {}
unsafe impl Send for Render {}
unsafe impl Sync for Render {}
unsafe impl Send for GridEventsLayout {}
unsafe impl Sync for GridEventsLayout {}
unsafe impl Send for Startup {}
unsafe impl Sync for Startup {}
unsafe impl Send for Style {}
unsafe impl Sync for Style {}

static MODES: Modes = Modes {
    sync_mode: offset_of!(TuiData, has_sync_mode),
    margins: offset_of!(TuiData, has_left_and_right_margin_mode),
    resize_enabled: offset_of!(TuiData, resize_events_enabled),
    grapheme: offset_of!(TuiData, mode_grapheme_clusters),
    theme: offset_of!(TuiData, mode_theme_updates),
    resize: offset_of!(TuiData, mode_resize_events),
    attr: offset_of!(TuiData, print_attr_id),
    underline: offset_of!(TuiData, can_set_underline_color),
    encoding: offset_of!(TuiData, input) + offset_of!(TermInput, key_encoding),
    primary_cb: offset_of!(TuiData, input) + offset_of!(TermInput, primary_device_attr_cb),
    mouse: offset_of!(TuiData, mouse_enabled),
    mouse_move: offset_of!(TuiData, mouse_move_enabled),
    underline_style: K_TERM_SET_UNDERLINE_STYLE,
    out: output::reovim_tui_out,
    flush: output::reovim_tui_flush_buf,
    set_if_empty: output::reovim_tui_terminfo_set_if_empty,
};

static ATTRS: Attrs = Attrs {
    attrs: offset_of!(TuiData, attrs),
    rgb: offset_of!(TuiData, rgb),
    clear_attrs: offset_of!(TuiData, clear_attrs),
    default_attr: offset_of!(TuiData, default_attr),
    enter_altfont_mode: offset_of!(TuiData, ext_enter_altfont_mode),
    url: offset_of!(TuiData, url),
    urlbuf: offset_of!(TuiData, urlbuf),
    bce: offset_of!(TuiData, bce),
    can_clear_attr: offset_of!(TuiData, can_clear_attr),
    set_underline_style: K_TERM_SET_UNDERLINE_STYLE,
    set_attributes: K_TERM_SET_ATTRIBUTES,
    exit_attribute_mode: K_TERM_EXIT_ATTRIBUTE_MODE,
    enter_bold_mode: K_TERM_ENTER_BOLD_MODE,
    enter_underline_mode: K_TERM_ENTER_UNDERLINE_MODE,
    enter_standout_mode: K_TERM_ENTER_STANDOUT_MODE,
    enter_reverse_mode: K_TERM_ENTER_REVERSE_MODE,
    enter_dim_mode: K_TERM_ENTER_DIM_MODE,
    enter_blink_mode: K_TERM_ENTER_BLINK_MODE,
    enter_italics_mode: K_TERM_ENTER_ITALICS_MODE,
    enter_strikethrough_mode: K_TERM_ENTER_STRIKETHROUGH_MODE,
    enter_secure_mode: K_TERM_ENTER_SECURE_MODE,
    set_rgb_foreground: K_TERM_SET_RGB_FOREGROUND,
    set_rgb_background: K_TERM_SET_RGB_BACKGROUND,
    set_a_foreground: K_TERM_SET_A_FOREGROUND,
    set_a_background: K_TERM_SET_A_BACKGROUND,
};

static DEVICE: Device = Device {
    tty: offset_of!(TuiData, output_handle),
    out_isatty: offset_of!(TuiData, out_isatty),
    rows: offset_of!(TuiData, ti) + TERMINFO_OFF_LINES,
    columns: offset_of!(TuiData, ti) + TERMINFO_OFF_COLS,
    stopped: offset_of!(TuiData, stopped),
    resize_enabled: offset_of!(TuiData, resize_events_enabled),
    default_rows: DFLT_ROWS,
    default_columns: DFLT_COLS,
    debug: false,
};

static LIFE: OnceLock<Life> = OnceLock::new();

static OUTPUT: Output = Output {
    buf: offset_of!(TuiData, buf),
    capacity: OUTBUF_SIZE,
    pos: offset_of!(TuiData, bufpos),
    alternate: offset_of!(TuiData, buf_to_flush),
    defs: offset_of!(TuiData, ti) + TERMINFO_OFF_DEFS,
    rgb: offset_of!(TuiData, ti) + TERMINFO_OFF_HAS_RGB,
    sync_output: offset_of!(TuiData, sync_output),
    invisible: offset_of!(TuiData, is_invisible),
    busy: offset_of!(TuiData, busy),
    want_invisible: offset_of!(TuiData, want_invisible),
    screenshot: offset_of!(TuiData, screenshot),
    screen_or_tmux: offset_of!(TuiData, screen_or_tmux),
    caps: K_TERM_COUNT,
    normal: K_TERM_CURSOR_NORMAL,
    hide: K_TERM_CURSOR_INVISIBLE,
    fg: K_TERM_SET_RGB_FOREGROUND,
    bg: K_TERM_SET_RGB_BACKGROUND,
};

static PROFILE: Profile = Profile {
    ti: offset_of!(TuiData, ti),
    ti_arena: offset_of!(TuiData, ti_arena),
    can_resize_screen: offset_of!(TuiData, can_resize_screen),
    reset_scroll_region: offset_of!(TuiData, ext_reset_scroll_region),
    enter_altfont_mode: offset_of!(TuiData, ext_enter_altfont_mode),
    set_cursor_color_as_str: offset_of!(TuiData, set_cursor_color_as_str),
    can_set_title: offset_of!(TuiData, can_set_title),
    enable_focus_reporting: offset_of!(TuiData, ext_enable_focus_reporting),
    disable_focus_reporting: offset_of!(TuiData, ext_disable_focus_reporting),
    key_encoding: offset_of!(TuiData, input) + offset_of!(TermInput, key_encoding),
    cursor_normal: K_TERM_CURSOR_NORMAL,
    cursor_invisible: K_TERM_CURSOR_INVISIBLE,
    to_status_line: K_TERM_TO_STATUS_LINE,
    from_status_line: K_TERM_FROM_STATUS_LINE,
    enter_italics_mode: K_TERM_ENTER_ITALICS_MODE,
    set_lr_margin: K_TERM_SET_LR_MARGIN,
    cursor_down: K_TERM_CURSOR_DOWN,
    enter_ca_mode: K_TERM_ENTER_CA_MODE,
    exit_ca_mode: K_TERM_EXIT_CA_MODE,
    reset_cursor_style: K_TERM_RESET_CURSOR_STYLE,
    set_cursor_style: K_TERM_SET_CURSOR_STYLE,
    carriage_return: K_TERM_CARRIAGE_RETURN,
    parm_up_cursor: K_TERM_PARM_UP_CURSOR,
    parm_down_cursor: K_TERM_PARM_DOWN_CURSOR,
    parm_right_cursor: K_TERM_PARM_RIGHT_CURSOR,
    parm_left_cursor: K_TERM_PARM_LEFT_CURSOR,
    set_a_foreground: K_TERM_SET_A_FOREGROUND,
    set_a_background: K_TERM_SET_A_BACKGROUND,
    set_rgb_foreground: K_TERM_SET_RGB_FOREGROUND,
    set_rgb_background: K_TERM_SET_RGB_BACKGROUND,
    set_cursor_color: K_TERM_SET_CURSOR_COLOR,
    reset_cursor_color: K_TERM_RESET_CURSOR_COLOR,
    set_underline_style: K_TERM_SET_UNDERLINE_STYLE,
};

static RENDER: Render = Render {
    grid: offset_of!(TuiData, grid),
    width: offset_of!(TuiData, width),
    height: offset_of!(TuiData, height),
    immediate_wrap_after_last_column: offset_of!(TuiData, immediate_wrap_after_last_column),
    url: offset_of!(TuiData, url),
    default_attr: offset_of!(TuiData, default_attr),
    rgb: offset_of!(TuiData, rgb),
    set_default_colors: offset_of!(TuiData, set_default_colors),
    can_clear_attr: offset_of!(TuiData, can_clear_attr),
    can_erase_chars: offset_of!(TuiData, can_erase_chars),
    reset_scroll_region: offset_of!(TuiData, ext_reset_scroll_region),
    cursor_home: K_TERM_CURSOR_HOME,
    carriage_return: K_TERM_CARRIAGE_RETURN,
    cursor_left: K_TERM_CURSOR_LEFT,
    parm_left_cursor: K_TERM_PARM_LEFT_CURSOR,
    cursor_right: K_TERM_CURSOR_RIGHT,
    parm_right_cursor: K_TERM_PARM_RIGHT_CURSOR,
    cursor_down: K_TERM_CURSOR_DOWN,
    parm_down_cursor: K_TERM_PARM_DOWN_CURSOR,
    cursor_up: K_TERM_CURSOR_UP,
    parm_up_cursor: K_TERM_PARM_UP_CURSOR,
    cursor_address: K_TERM_CURSOR_ADDRESS,
    exit_attribute_mode: K_TERM_EXIT_ATTRIBUTE_MODE,
    clear_screen: K_TERM_CLEAR_SCREEN,
    clr_eos: K_TERM_CLR_EOS,
    clr_eol: K_TERM_CLR_EOL,
    erase_chars: K_TERM_ERASE_CHARS,
    change_scroll_region: K_TERM_CHANGE_SCROLL_REGION,
    set_lr_margin: K_TERM_SET_LR_MARGIN,
    attrs: attrs::reovim_tui_update_attrs,
    differ: attrs::reovim_tui_attrs_differ,
};

static GRID_EVENTS: GridEventsLayout = GridEventsLayout {
    row: offset_of!(TuiData, row),
    col: offset_of!(TuiData, col),
    loop_: offset_of!(TuiData, loop_),
    invalid_regions: offset_of!(TuiData, invalid_regions),
    pending_resize_events: offset_of!(TuiData, pending_resize_events),
    is_starting: offset_of!(TuiData, is_starting),
    can_scroll: offset_of!(TuiData, can_scroll),
    can_change_scroll_region: offset_of!(TuiData, can_change_scroll_region),
    can_set_lr_margin: offset_of!(TuiData, can_set_lr_margin),
    attrs: offset_of!(TuiData, attrs),
    clear_attrs: offset_of!(TuiData, clear_attrs),
    set_default_colors: offset_of!(TuiData, set_default_colors),
    stopped: offset_of!(TuiData, stopped),
    delete_line: K_TERM_DELETE_LINE,
    parm_delete_line: K_TERM_PARM_DELETE_LINE,
    insert_line: K_TERM_INSERT_LINE,
    parm_insert_line: K_TERM_PARM_INSERT_LINE,
};

static STARTUP: Startup = Startup {
    bufpos: offset_of!(TuiData, bufpos),
    default_attr: offset_of!(TuiData, default_attr),
    can_clear_attr: offset_of!(TuiData, can_clear_attr),
    is_invisible: offset_of!(TuiData, is_invisible),
    want_invisible: offset_of!(TuiData, want_invisible),
    busy: offset_of!(TuiData, busy),
    set_cursor_color_as_str: offset_of!(TuiData, set_cursor_color_as_str),
    cursor_has_color: offset_of!(TuiData, cursor_has_color),
    resize_events_enabled: offset_of!(TuiData, resize_events_enabled),
    grapheme_clusters: offset_of!(TuiData, mode_grapheme_clusters),
    resize_events: offset_of!(TuiData, mode_resize_events),
    theme_updates: offset_of!(TuiData, mode_theme_updates),
    showing_mode: offset_of!(TuiData, showing_mode),
    enable_focus_reporting: offset_of!(TuiData, ext_enable_focus_reporting),
    disable_focus_reporting: offset_of!(TuiData, ext_disable_focus_reporting),
    out_fd: offset_of!(TuiData, out_fd),
    out_isatty: offset_of!(TuiData, out_isatty),
    tui_data: offset_of!(TuiData, input) + offset_of!(TermInput, tui_data),
    ti_arena: offset_of!(TuiData, ti_arena),
    term: offset_of!(TuiData, term),
    ti: offset_of!(TuiData, ti),
    terminfo_found_in_db: offset_of!(TuiData, terminfo_found_in_db),
    screen_or_tmux: offset_of!(TuiData, screen_or_tmux),
    rgb: offset_of!(TuiData, rgb),
    can_change_scroll_region: offset_of!(TuiData, can_change_scroll_region),
    can_set_lr_margin: offset_of!(TuiData, can_set_lr_margin),
    can_scroll: offset_of!(TuiData, can_scroll),
    can_erase_chars: offset_of!(TuiData, can_erase_chars),
    immediate_wrap_after_last_column: offset_of!(TuiData, immediate_wrap_after_last_column),
    bce: offset_of!(TuiData, bce),
    has_left_and_right_margin_mode: offset_of!(TuiData, has_left_and_right_margin_mode),
    has_sync_mode: offset_of!(TuiData, has_sync_mode),
    output_handle: offset_of!(TuiData, output_handle),
    write_loop: offset_of!(TuiData, write_loop),
    change_scroll_region: K_TERM_CHANGE_SCROLL_REGION,
    set_lr_margin: K_TERM_SET_LR_MARGIN,
    delete_line: K_TERM_DELETE_LINE,
    parm_delete_line: K_TERM_PARM_DELETE_LINE,
    insert_line: K_TERM_INSERT_LINE,
    parm_insert_line: K_TERM_PARM_INSERT_LINE,
    erase_chars: K_TERM_ERASE_CHARS,
    enter_ca_mode: K_TERM_ENTER_CA_MODE,
    keypad_xmit: K_TERM_KEYPAD_XMIT,
    clear_screen: K_TERM_CLEAR_SCREEN,
    set_underline_style: K_TERM_SET_UNDERLINE_STYLE,
    stdout_fd: STDOUT_FILENO,
    intr: UV_EINTR,
};

static STYLE: Style = Style {
    cursor_shapes: offset_of!(TuiData, cursor_shapes),
    showing_mode: offset_of!(TuiData, showing_mode),
    set_cursor_color_as_str: offset_of!(TuiData, set_cursor_color_as_str),
    cursor_has_color: offset_of!(TuiData, cursor_has_color),
    want_invisible: offset_of!(TuiData, want_invisible),
    out_isatty: offset_of!(TuiData, out_isatty),
    output_handle: offset_of!(TuiData, output_handle),
    verbose: offset_of!(TuiData, verbose),
    title_enabled: offset_of!(TuiData, title_enabled),
    can_set_title: offset_of!(TuiData, can_set_title),
    ti: offset_of!(TuiData, ti),
    term: offset_of!(TuiData, term),
    terminfo_found_in_db: offset_of!(TuiData, terminfo_found_in_db),
    ttimeout: offset_of!(TuiData, input) + offset_of!(TermInput, ttimeout),
    ttimeoutlen: offset_of!(TuiData, input) + offset_of!(TermInput, ttimeoutlen),
    sync_output: offset_of!(TuiData, sync_output),
    attrs: offset_of!(TuiData, attrs),
    rgb: offset_of!(TuiData, rgb),
    is_starting: offset_of!(TuiData, is_starting),
    screenshot: offset_of!(TuiData, screenshot),
    bufpos: offset_of!(TuiData, bufpos),
    clear_screen: K_TERM_CLEAR_SCREEN,
    set_cursor_color: K_TERM_SET_CURSOR_COLOR,
    reset_cursor_color: K_TERM_RESET_CURSOR_COLOR,
    set_cursor_style: K_TERM_SET_CURSOR_STYLE,
    reset_cursor_style: K_TERM_RESET_CURSOR_STYLE,
    to_status_line: K_TERM_TO_STATUS_LINE,
    from_status_line: K_TERM_FROM_STATUS_LINE,
    unix_platform: cfg!(unix),
};

pub(super) fn modes() -> &'static Modes {
    &MODES
}
pub(super) fn attrs_host() -> &'static Attrs {
    &ATTRS
}
pub(super) fn device_host() -> &'static Device {
    &DEVICE
}
pub(super) fn life_host() -> &'static Life {
    LIFE.get_or_init(|| Life {
        loop_: offset_of!(TuiData, loop_),
        winch_handle: offset_of!(TuiData, winch_handle),
        startup_delay_timer: offset_of!(TuiData, startup_delay_timer),
        attrs: offset_of!(TuiData, attrs),
        input: offset_of!(TuiData, input),
        tk_ti_hook_fn: offset_of!(TuiData, input) + offset_of!(TermInput, tk_ti_hook_fn),
        input_loop: offset_of!(TuiData, input) + offset_of!(TermInput, loop_),
        did_eof: offset_of!(TuiData, input)
            + offset_of!(TermInput, read_stream)
            + unsafe { rstream_host::native_host().did_eof },
        in_fd: offset_of!(TuiData, input) + offset_of!(TermInput, in_fd),
        grid: offset_of!(TuiData, grid),
        term: offset_of!(TuiData, term),
        ti: offset_of!(TuiData, ti),
        rgb: offset_of!(TuiData, rgb),
        width: offset_of!(TuiData, width),
        height: offset_of!(TuiData, height),
        is_starting: offset_of!(TuiData, is_starting),
        stopped: offset_of!(TuiData, stopped),
        url: offset_of!(TuiData, url),
        invalid_regions: offset_of!(TuiData, invalid_regions),
        urlbuf: offset_of!(TuiData, urlbuf),
        output_handle: offset_of!(TuiData, output_handle),
        write_loop: offset_of!(TuiData, write_loop),
        ti_arena: offset_of!(TuiData, ti_arena),
        enable_focus_reporting: offset_of!(TuiData, ext_enable_focus_reporting),
        disable_focus_reporting: offset_of!(TuiData, ext_disable_focus_reporting),
        cursor_has_color: offset_of!(TuiData, cursor_has_color),
        mouse_enabled_save: offset_of!(TuiData, mouse_enabled_save),
        size: size_of::<TuiData>(),
        ti_size: TERMINFO_ENTRY_SIZE,
        exit_attribute_mode: K_TERM_EXIT_ATTRIBUTE_MODE,
        cursor_normal: K_TERM_CURSOR_NORMAL,
        reset_cursor_style: K_TERM_RESET_CURSOR_STYLE,
        keypad_local: K_TERM_KEYPAD_LOCAL,
        reset_cursor_color: K_TERM_RESET_CURSOR_COLOR,
        exit_ca_mode: K_TERM_EXIT_CA_MODE,
        winch: SIGWINCH,
        stop: SIGSTOP,
        start: startup::reovim_tui_terminfo_start,
    })
}
pub(super) fn output_host() -> &'static Output {
    &OUTPUT
}
pub(super) fn profile_host() -> &'static Profile {
    &PROFILE
}
pub(super) fn render_host() -> &'static Render {
    &RENDER
}
pub(super) fn grid_events_host() -> &'static GridEventsLayout {
    &GRID_EVENTS
}
pub(super) fn startup_host() -> &'static Startup {
    &STARTUP
}
pub(super) fn style_host() -> &'static Style {
    &STYLE
}

#[unsafe(export_name = "tui_add_url")]
pub unsafe extern "C" fn c_tui_add_url(_tui: Tui, url: *const u8) -> i32 {
    unsafe { attrs::reovim_tui_add_url(url) }
}
#[unsafe(export_name = "tui_bell")]
pub unsafe extern "C" fn c_tui_bell(tui: Tui) {
    unsafe { output::reovim_tui_bell(tui) }
}
#[unsafe(export_name = "tui_busy_start")]
pub unsafe extern "C" fn c_tui_busy_start(tui: Tui) {
    unsafe { output::reovim_tui_busy_start(tui) }
}
#[unsafe(export_name = "tui_busy_stop")]
pub unsafe extern "C" fn c_tui_busy_stop(tui: Tui) {
    unsafe { output::reovim_tui_busy_stop(tui) }
}
#[unsafe(export_name = "tui_chdir")]
pub unsafe extern "C" fn c_tui_chdir(_tui: Tui, path: ApiString) {
    unsafe { style::reovim_tui_chdir(path) }
}
#[unsafe(export_name = "tui_default_colors_set")]
pub unsafe extern "C" fn c_tui_default_colors_set(
    tui: Tui,
    rgb_fg: i64,
    rgb_bg: i64,
    rgb_sp: i64,
    cterm_fg: i64,
    cterm_bg: i64,
) {
    unsafe {
        events::reovim_tui_default_colors_set(tui, rgb_fg, rgb_bg, rgb_sp, cterm_fg, cterm_bg)
    }
}
#[unsafe(export_name = "tui_enable_extended_underline")]
pub unsafe extern "C" fn c_tui_enable_extended_underline(tui: Tui) {
    unsafe { super::reovim_tui_enable_extended_underline(tui) }
}
#[unsafe(export_name = "tui_flush")]
pub unsafe extern "C" fn c_tui_flush(tui: Tui) {
    unsafe { events::reovim_tui_flush(tui) }
}
#[unsafe(export_name = "tui_grid_clear")]
pub unsafe extern "C" fn c_tui_grid_clear(tui: Tui, _g: i64) {
    unsafe { events::reovim_tui_grid_clear(tui) }
}
#[unsafe(export_name = "tui_grid_cursor_goto")]
pub unsafe extern "C" fn c_tui_grid_cursor_goto(tui: Tui, _grid: i64, row: i64, col: i64) {
    unsafe { events::reovim_tui_grid_cursor_goto(tui, row, col) }
}
#[unsafe(export_name = "tui_grid_resize")]
pub unsafe extern "C" fn c_tui_grid_resize(tui: Tui, _g: i64, width: i64, height: i64) {
    unsafe { events::reovim_tui_grid_resize(tui, width, height) }
}
#[unsafe(export_name = "tui_grid_scroll")]
pub unsafe extern "C" fn c_tui_grid_scroll(
    tui: Tui,
    _g: i64,
    startrow: i64,
    endrow: i64,
    startcol: i64,
    endcol: i64,
    rows: i64,
    _cols: i64,
) {
    unsafe { events::reovim_tui_grid_scroll(tui, startrow, endrow, startcol, endcol, rows) }
}
#[unsafe(export_name = "tui_guess_size")]
pub unsafe extern "C" fn c_tui_guess_size(tui: Tui) {
    unsafe { device::reovim_tui_guess_size(tui) }
}
#[unsafe(export_name = "tui_handle_term_mode")]
pub unsafe extern "C" fn c_tui_handle_term_mode(tui: Tui, mode: i32, state: i32) {
    unsafe { super::reovim_tui_handle_term_mode(tui, mode, state) }
}
#[unsafe(export_name = "tui_hl_attr_define")]
pub unsafe extern "C" fn c_tui_hl_attr_define(
    tui: Tui,
    id: i64,
    attrs: HlAttrs,
    cterm_attrs: HlAttrs,
    _info: ApiArray,
) {
    unsafe { events::reovim_tui_hl_attr_define(tui, id, attrs, cterm_attrs) }
}
#[unsafe(export_name = "tui_is_stopped")]
pub unsafe extern "C" fn c_tui_is_stopped(tui: Tui) -> bool {
    unsafe { events::reovim_tui_is_stopped(tui) }
}
#[unsafe(export_name = "tui_mode_change")]
pub unsafe extern "C" fn c_tui_mode_change(tui: Tui, _mode: ApiString, mode_idx: i64) {
    unsafe { style::reovim_tui_mode_change(tui, mode_idx) }
}
#[unsafe(export_name = "tui_mode_info_set")]
pub unsafe extern "C" fn c_tui_mode_info_set(tui: Tui, enabled: bool, args: ApiArray) {
    unsafe { style::reovim_tui_mode_info_set(tui, enabled, args) }
}
#[unsafe(export_name = "tui_mouse_off")]
pub unsafe extern "C" fn c_tui_mouse_off(tui: Tui) {
    unsafe { super::reovim_tui_mouse_off(tui) }
}
#[unsafe(export_name = "tui_mouse_on")]
pub unsafe extern "C" fn c_tui_mouse_on(tui: Tui) {
    unsafe { super::reovim_tui_mouse_on(tui) }
}
#[unsafe(export_name = "tui_option_set")]
pub unsafe extern "C" fn c_tui_option_set(tui: Tui, name: ApiString, value: ApiObject) {
    unsafe { style::reovim_tui_option_set(tui, name, value) }
}
#[unsafe(export_name = "tui_query_bg_color")]
pub unsafe extern "C" fn c_tui_query_bg_color(tui: Tui) {
    unsafe { super::reovim_tui_query_bg_color(tui) }
}
#[unsafe(export_name = "tui_raw_line")]
pub unsafe extern "C" fn c_tui_raw_line(
    tui: Tui,
    _g: i64,
    linerow: i64,
    startcol: i64,
    endcol: i64,
    clearcol: i64,
    clearattr: i64,
    flags: i32,
    chunk: *const u32,
    attrs: *const i32,
) {
    unsafe {
        events::reovim_tui_raw_line(
            tui, linerow, startcol, endcol, clearcol, clearattr, flags, chunk, attrs,
        )
    }
}
#[unsafe(export_name = "tui_screenshot")]
pub unsafe extern "C" fn c_tui_screenshot(tui: Tui, path: ApiString) {
    unsafe { style::reovim_tui_screenshot(tui, path) }
}
#[unsafe(export_name = "tui_set_icon")]
pub unsafe extern "C" fn c_tui_set_icon(tui: Tui, icon: ApiString) {
    unsafe { events::reovim_tui_set_icon(tui, icon) }
}
#[unsafe(export_name = "tui_set_key_encoding")]
pub unsafe extern "C" fn c_tui_set_key_encoding(tui: Tui) {
    unsafe { super::reovim_tui_set_key_encoding(tui) }
}
#[unsafe(export_name = "tui_set_size")]
pub unsafe extern "C" fn c_tui_set_size(tui: Tui, width: i32, height: i32) {
    unsafe { events::reovim_tui_set_size(tui, width, height) }
}
#[unsafe(export_name = "tui_set_title")]
pub unsafe extern "C" fn c_tui_set_title(tui: Tui, title: ApiString) {
    unsafe { style::reovim_tui_set_title(tui, title) }
}
#[unsafe(export_name = "tui_start")]
pub unsafe extern "C" fn c_tui_start(
    tui_p: *mut Tui,
    width: *mut i32,
    height: *mut i32,
    term: *mut *mut u8,
    rgb: *mut bool,
) {
    unsafe { life::reovim_tui_start(tui_p, width, height, term, rgb) }
}
#[unsafe(export_name = "tui_stop")]
pub unsafe extern "C" fn c_tui_stop(tui: Tui) {
    unsafe { life::reovim_tui_stop(tui) }
}
#[unsafe(export_name = "tui_suspend")]
pub unsafe extern "C" fn c_tui_suspend(tui: Tui) {
    unsafe { life::reovim_tui_suspend(tui) }
}
#[unsafe(export_name = "tui_ui_send")]
pub unsafe extern "C" fn c_tui_ui_send(tui: Tui, content: ApiString) {
    unsafe { output::reovim_tui_ui_send(tui, content) }
}
#[unsafe(export_name = "tui_update_menu")]
pub unsafe extern "C" fn c_tui_update_menu(tui: Tui) {
    unsafe { events::reovim_tui_update_menu(tui) }
}
#[unsafe(export_name = "tui_visual_bell")]
pub unsafe extern "C" fn c_tui_visual_bell(tui: Tui) {
    unsafe { output::reovim_tui_visual_bell(tui) }
}
