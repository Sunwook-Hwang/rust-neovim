//! Message history and scrollback borrow Native state and allocator ownership.
pub(crate) mod retired;
use crate::{allocation::AllocationHost, decoration::ApiString};
use core::{ffi::c_void, ptr};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Chunk {
    pub text: ApiString,
    pub highlight: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Highlighted {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut Chunk,
}
#[repr(C)]
pub struct History {
    pub next: *mut History,
    pub previous: *mut History,
    pub message: Highlighted,
    pub kind: *mut u8,
    pub temporary: bool,
    pub append: bool,
}
#[repr(C)]
pub struct Scroll {
    pub next: *mut Scroll,
    pub previous: *mut Scroll,
    pub eol: i8,
    pub column: i32,
    pub highlight: i32,
    pub text: [u8; 0],
}
#[repr(C)]
pub struct SourceFrame {
    pub line: i32,
    pub name: *mut u8,
    pub kind: i32,
    pub info: *mut c_void,
}
use crate::ffi::libc_ext::snprintf;
use retired::reovim_message_core_host;
#[repr(C)]
pub struct MessageData {
    pub source: ApiString,
    pub percent: i64,
    pub title: ApiString,
    pub status: ApiString,
    pub data: crate::decoration::ApiDict,
}
#[repr(C)]
pub struct Host {
    pub jump_owner: *const crate::cursor::mouse::jump::Host,
    pub allocation: *const AllocationHost,
    pub first: *mut *mut History,
    pub last: *mut *mut History,
    pub temporary: *mut *mut History,
    pub length: *mut i32,
    pub maximum: *mut i32,
    pub clear_temporary: *mut bool,
    pub history_off: *mut bool,
    pub silent: *mut i32,
    pub kind: *mut *const u8,
    pub append: *mut bool,
    pub history_added: *mut bool,
    pub scroll_last: *mut *mut Scroll,
    pub scroll_clear: *mut i32,
    pub keys: *const crate::keycodes::KeyHost,
    pub arrays: *const crate::garray::ArrayHost,
    pub special_buffer: *mut u8,
    pub unescape_buffer: *mut u8,
    pub trigger: *mut *const u8,
    pub redirection_column: *mut i32,
    pub verbose_file: *const *const u8,
    pub previous_verbose_kind: *mut *const u8,
    pub verbose_kind: *const *const u8,
    pub skip_verbose: *mut bool,
    pub scroll: *mut i32,
    pub command_row: *mut i32,
    pub message_row: *mut i32,
    pub text: *const crate::value::expression::text::TextHost,
    pub options: *const crate::options::OptionHost,
    pub breaks: crate::grapheme::Break,
    pub arabic: *const i32,
    pub bidi: *const i32,
    pub display_flags: *const u32,
    pub uhex_mask: u32,
    pub interrupt: *mut bool,
    pub column: *mut i32,
    pub columns: *const i32,
    pub clear_command: *mut bool,
    pub mode_displayed: *mut bool,
    pub ui: *const crate::ui::UiHost,
    pub highlights: [i32; 2],
    pub chunks: *mut *mut crate::decoration::ApiArray,
    pub last_chunk: *mut crate::garray::GArray,
    pub last_attribute: *mut i32,
    pub last_highlight: *mut i32,
    pub skip_flush: *mut bool,
    pub overwrite: *mut bool,
    pub message_id: *mut crate::decoration::ApiObject,
    pub next_id: *mut i64,
    pub showmode_clear: *mut bool,
    pub scrolled: *mut i32,
    pub command_height: *const i64,
    pub scrolled_ignore: *mut bool,
    pub wait_return: *mut bool,
    pub did_any: *mut bool,
    pub embedded: *const bool,
    pub headless: *const bool,
    pub default_grid: *const crate::compositor::Grid,
    pub command_drawn: *mut bool,
    pub file_info: *mut bool,
    pub redirect_off: *mut bool,
    pub redirect_file: *const *mut c_void,
    pub redirect_register: *const i32,
    pub redirect_variable: *const bool,
    pub capture: *const *mut crate::garray::GArray,
    pub verbose_stream: *mut *mut c_void,
    pub verbose_opened: *mut bool,
    pub registers: *const crate::input::register::RegisterHost,
    pub evaluator: *const crate::value::expression::evaluator::EvaluatorHost,
    pub value_control: *const crate::value::control::ControlHost,
    pub print_callback: *mut crate::value::Callback,
    pub silent_mode: *const bool,
    pub verbose_level: *const i64,
    pub information: *const bool,
    pub standard_out: *const *mut c_void,
    pub standard_error: *const *mut c_void,
    pub did_out: *mut bool,
    pub grids: *const crate::grid::controller::Host,
    pub compositor: *const crate::compositor::CompositorHost,
    pub view: *mut crate::grid::controller::View,
    pub position: *mut i32,
    pub position_flushed: *mut i32,
    pub scrolled_flushed: *mut i32,
    pub scroll_discount: *mut i32,
    pub rows: *const i32,
    pub state: *mut i32,
    pub redraw_command: *mut bool,
    pub command_rightleft: *const bool,
    pub did_scroll: *mut bool,
    pub redraw_flags: *const u32,
    pub groups: *const crate::highlight_group::boundary::BoundaryHost,
    pub did_wait: *mut bool,
    pub redrawing_command: *const bool,
    pub more: *mut i32,
    pub no_more: *const bool,
    pub lines_left: *mut i32,
    pub exmode: *const bool,
    pub quit_more: *mut bool,
    pub confirm_buttons: *mut *mut u8,
    pub ruler_column: *const i32,
    pub shell_bell: u32,
    pub kept: *mut *mut u8,
    pub kept_more: *mut bool,
    pub kept_highlight: *mut i32,
    pub prompt_input: *const crate::input::prompt::PromptHost,
    pub pager_entered: *mut bool,
    pub confirm_used: *mut i32,
    pub skip_redraw: *mut bool,
    pub resize_events: *const *mut c_void,
    pub need_clear: *mut bool,
    pub exiting: *const bool,
    pub error_displayed: *mut bool,
    pub error_silent: *const i32,
    pub assert_fails: *const bool,
    pub testing: *const bool,
    pub command_mode: i32,
    pub mbyte: *const crate::value::mbyte::MbyteHost,
    pub multihl: *mut i32,
    pub message_entered: *mut i32,
    pub screen: *const crate::screen::ScreenHost,
    pub message_flags: *mut i32,
    pub message_wait: *mut i32,
    pub global_busy: *mut i32,
    pub need_timestamps: *const bool,
    pub check_timestamps: unsafe extern "C-unwind" fn(i32) -> i32,
    pub ignored_keys: [i32; 12],

    pub sleep_host: *const crate::command::lifecycle::LifecycleHost,
    pub do_redraw: *mut bool,
    pub last_source: *mut *mut u8,
    pub last_source_line: *mut i32,
    pub source_stack: *const crate::garray::GArray,
    pub source_recursive: *mut bool,
    pub pending: *const crate::ex_eval::pending::PendingHost,
    pub error_off: *const i32,
    pub error_skip: *const i32,
    pub debug_option: *const *const u8,
    pub called_error: *mut i32,
    pub severe_error: *mut bool,
    pub did_error: *mut i32,
    pub assert_message: *mut *mut u8,
    pub assert_line: *mut i64,
    pub assert_context: *mut *mut u8,
    pub error_no_redirect: *const bool,
    pub exit_value: *mut i32,
    pub command_silent: *mut bool,
    pub error_bell: *const i32,
    pub nowait: *mut bool,
    pub error_highlight: i32,
    pub filter_match: *mut crate::regex::Match,
    pub filter_force: *const bool,
    pub vars: *const crate::value::expression::evaluator::vars::VarRuntimeHost,
    pub formatter: *const crate::format::output::FormatHost,
    pub progress_target: *mut i32,
    pub messages_option: *const *mut u8,
    pub invalid_argument: *const u8,
    pub confirm_text: *mut *mut u8,
    pub warning_index: i32,
    pub warning_highlight: i32,
    pub io_buffer: *mut u8,
    pub io_capacity: usize,
    pub error_buffer: *mut u8,
    pub multiline_buffer: *mut u8,
    pub multiline_capacity: usize,
    pub line_buffer: *mut u8,
    pub report: *const i64,
}
unsafe fn free_highlighted(message: Highlighted, h: &Host) {
    unsafe {
        for i in 0..message.size {
            ((*h.allocation).free)((*message.items.add(i)).text.data.cast());
        }
        ((*h.allocation).free)(message.items.cast());
    }
}
unsafe fn free_history(entry: *mut History, h: &Host) {
    unsafe {
        if (*entry).next.is_null() {
            *h.last = (*entry).previous;
        } else {
            (*(*entry).next).previous = (*entry).previous;
        }
        if (*entry).previous.is_null() {
            *h.first = (*entry).next;
        } else {
            (*(*entry).previous).next = (*entry).next;
        }
        if entry == *h.temporary {
            *h.temporary = (*entry).next;
        }
        free_highlighted((*entry).message, h);
        ((*h.allocation).free)((*entry).kind.cast());
        ((*h.allocation).free)(entry.cast());
    }
}
unsafe fn clear_history(keep: i32, h: &Host) {
    unsafe {
        while *h.length > keep || (keep == 0 && !(*h.first).is_null()) {
            *h.length -= i32::from(!(**h.first).temporary);
            free_history(*h.first, h);
        }
    }
}
unsafe fn clear_temporary(h: &Host) {
    unsafe {
        while !(*h.temporary).is_null() {
            let next = (**h.temporary).next;
            if (**h.temporary).temporary {
                free_history(*h.temporary, h);
            }
            *h.temporary = next;
        }
    }
}
unsafe fn add_highlighted(message: Highlighted, temporary: bool, h: &Host) {
    unsafe {
        if *h.clear_temporary {
            clear_temporary(h);
            *h.clear_temporary = false;
        }
        if *h.history_off || *h.silent != 0 {
            free_highlighted(message, h);
            return;
        }
        let entry = ((*h.allocation).malloc)(core::mem::size_of::<History>()).cast::<History>();
        (*entry).message = message;
        (*entry).temporary = temporary;
        (*entry).kind = if (*h.kind).is_null() {
            ptr::null_mut()
        } else {
            crate::allocation::reovim_xstrdup(*h.kind, h.allocation)
        };
        (*entry).previous = *h.last;
        (*entry).next = ptr::null_mut();
        (*entry).append = *h.append;
        if (*h.first).is_null() {
            *h.first = entry;
        }
        if !(*h.last).is_null() {
            (**h.last).next = entry;
        }
        if (*h.temporary).is_null() {
            *h.temporary = entry;
        }
        *h.length += i32::from(!temporary);
        *h.last = entry;
        *h.history_added = true;
        clear_history(*h.maximum, h);
    }
}
unsafe fn add_history(mut text: *const u8, len: i32, highlight: i32, h: &Host) {
    unsafe {
        let mut size = if len < 0 {
            crate::garray::string_len(text)
        } else {
            len as usize
        };
        while size > 0 && *text == b'\n' {
            size -= 1;
            text = text.add(1);
        }
        while size > 0 && *text.add(size - 1) == b'\n' {
            size -= 1;
        }
        if size == 0 {
            return;
        }
        let data = crate::allocation::reovim_xmemdupz(text.cast(), size, h.allocation).cast();
        let items = ((*h.allocation).realloc)(ptr::null_mut(), 8 * core::mem::size_of::<Chunk>())
            .cast::<Chunk>();
        items.write(Chunk {
            text: ApiString { data, size },
            highlight,
        });
        add_highlighted(
            Highlighted {
                size: 1,
                capacity: 8,
                items,
            },
            false,
            h,
        );
    }
}
unsafe fn line_start(mut chunk: *mut Scroll) -> *mut Scroll {
    unsafe {
        while !chunk.is_null() && !(*chunk).previous.is_null() && (*(*chunk).previous).eol == 0 {
            chunk = (*chunk).previous;
        }
        chunk
    }
}
unsafe fn end_line(h: &Host) {
    unsafe {
        if !(*h.scroll_last).is_null() {
            (**h.scroll_last).eol = 1;
        }
    }
}
unsafe fn clear_scroll(all: bool, h: &Host) {
    unsafe {
        let last = if all {
            h.scroll_last
        } else {
            if (*h.scroll_last).is_null() {
                return;
            }
            ptr::addr_of_mut!((*line_start(*h.scroll_last)).previous)
        };
        while !(*last).is_null() {
            let previous = (**last).previous;
            ((*h.allocation).free)((*last).cast());
            *last = previous;
        }
    }
}
unsafe fn restart_scroll(h: &Host) {
    unsafe {
        *h.scroll_clear = 2;
        if (*h.scroll_last).is_null() || (**h.scroll_last).eol != 0 {
            return;
        }
        let mut chunk = line_start(*h.scroll_last);
        *h.scroll_last = (*chunk).previous;
        if !(*h.scroll_last).is_null() {
            (**h.scroll_last).next = ptr::null_mut();
        }
        while !chunk.is_null() {
            let next = (*chunk).next;
            ((*h.allocation).free)(chunk.cast());
            chunk = next;
        }
    }
}
unsafe fn start_scroll(h: &Host) {
    unsafe {
        if *h.scroll_clear == 2 {
            restart_scroll(h);
        } else {
            end_line(h);
            *h.scroll_clear = 2;
        }
    }
}
unsafe fn store_scroll(
    start: *mut *const u8,
    end: *const u8,
    highlight: i32,
    column: *mut i32,
    finish: i32,
    h: &Host,
) {
    unsafe {
        if *h.scroll_clear == 1 || *h.scroll_clear == 3 {
            clear_scroll(*h.scroll_clear == 1, h);
            end_line(h);
            if *h.scroll_clear == 3 && end > *start && **start == b'\n' {
                *start = (*start).add(1);
            }
            *h.scroll_clear = 0;
        }
        if end > *start {
            let size = end.offset_from(*start) as usize;
            let chunk = ((*h.allocation).malloc)(core::mem::offset_of!(Scroll, text) + size + 1)
                .cast::<Scroll>();
            (*chunk).eol = finish as i8;
            (*chunk).column = *column;
            (*chunk).highlight = highlight;
            let data = ptr::addr_of_mut!((*chunk).text).cast::<u8>();
            ptr::copy_nonoverlapping(*start, data, size);
            *data.add(size) = 0;
            (*chunk).previous = *h.scroll_last;
            if !(*h.scroll_last).is_null() {
                (**h.scroll_last).next = chunk;
            }
            *h.scroll_last = chunk;
            (*chunk).next = ptr::null_mut();
        } else if finish != 0 && !(*h.scroll_last).is_null() {
            (**h.scroll_last).eol = 1;
        }
        *start = end;
        *column = 0;
    }
}
macro_rules! export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Native message storage and allocator lifetimes obey the original message contract.
 pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const Host)->$ret {unsafe {let $h=&*host;$body}}
 };
}
export!(reovim_hl_msg_free,(message:Highlighted)->(),h,{free_highlighted(message,h)});
export!(reovim_msg_hist_add,(text:*const u8,len:i32,highlight:i32)->(),h,{add_history(text,len,highlight,h)});
export!(reovim_msg_hist_add_multihl,(message:Highlighted,temporary:bool,data:*mut c_void)->(),h,{let _=data;add_highlighted(message,temporary,h)});
export!(reovim_msg_hist_free_msg,(entry:*mut History)->(),h,{free_history(entry,h)});
export!(reovim_msg_hist_clear,(keep:i32)->(),h,{clear_history(keep,h)});
export!(reovim_msg_hist_clear_temp,()->(),h,{clear_temporary(h)});
export!(reovim_store_sb_text,(start:*mut *const u8,end:*const u8,highlight:i32,column:*mut i32,finish:i32)->(),h,{store_scroll(start,end,highlight,column,finish,h)});
export!(reovim_may_clear_sb_text,()->(),h,{flush_external(h);*h.scroll_clear=1;*h.clear_temporary=true;});
export!(reovim_sb_text_start_cmdline,()->(),h,{start_scroll(h)});
export!(reovim_sb_text_restart_cmdline,()->(),h,{restart_scroll(h)});
export!(reovim_sb_text_end_cmdline,()->(),h,{*h.scroll_clear=3;});
export!(reovim_clear_sb_text,(all:bool)->(),h,{clear_scroll(all,h)});
export!(reovim_msg_sb_start,(chunk:*mut Scroll)->*mut Scroll,h,{let _=h;line_start(chunk)});
export!(reovim_msg_sb_eol,()->(),h,{end_line(h)});

unsafe fn special_text(cursor: *mut *const u8, spaces: bool, less: bool, h: &Host) -> *const u8 {
    unsafe {
        let unescaped =
            crate::text_unicode::reovim_text_mb_unescape(cursor, h.unescape_buffer, 128, 254, 88);
        if !unescaped.is_null() {
            return unescaped;
        }
        let mut text = *cursor;
        let mut code = i32::from(*text);
        let mut modifiers = 0;
        let mut special = false;
        if code == 128 && *text.add(1) != 0 && *text.add(2) != 0 {
            if *text.add(1) == 252 {
                modifiers = i32::from(*text.add(2));
                text = text.add(3);
                code = i32::from(*text);
            }
            if code == 128 && *text.add(1) != 0 && *text.add(2) != 0 {
                let a = i32::from(*text.add(1));
                let b = i32::from(*text.add(2));
                code = if a == 254 {
                    128
                } else if a == 255 {
                    -(255 + (88 << 8))
                } else {
                    -(a + (b << 8))
                };
                text = text.add(2);
            }
            special = code < 0 || modifiers != 0;
        }
        if code >= 0 && crate::utf8::lead_length(code as u8) > 1 {
            *cursor = text;
            let decoded = crate::text_unicode::reovim_text_mb_unescape(
                cursor,
                h.unescape_buffer,
                128,
                254,
                88,
            );
            if !decoded.is_null() {
                code = crate::utf8::reovim_utf_ptr2char(decoded);
            } else {
                *cursor = text.add(1);
            }
        } else {
            *cursor = text.add(usize::from(*text != 0));
        }
        if special || code < 32 || (spaces && code == 32) || (less && code == 60) {
            return crate::keycodes::reovim_get_special_key_name(code, modifiers, h.keys);
        }
        *h.special_buffer = code as u8;
        *h.special_buffer.add(1) = 0;
        h.special_buffer
    }
}
unsafe fn special_save(text: *const u8, spaces: bool, less: bool, h: &Host) -> *mut u8 {
    unsafe {
        let mut array = crate::garray::GArray {
            len: 0,
            maxlen: 0,
            itemsize: 1,
            growsize: 40,
            data: ptr::null_mut(),
        };
        let mut cursor = text;
        while *cursor != 0 {
            let part = special_text(&mut cursor, spaces, less, h);
            crate::garray::reovim_ga_concat(h.arrays, &mut array, part);
        }
        crate::garray::reovim_ga_append(h.arrays, &mut array, 0);
        array.data
    }
}
unsafe fn special_arena(
    text: *const u8,
    spaces: bool,
    less: bool,
    arena: *mut crate::allocation::Arena,
    h: &Host,
) -> *mut u8 {
    unsafe {
        let mut cursor = text;
        let mut length = 0;
        while *cursor != 0 {
            length += crate::garray::string_len(special_text(&mut cursor, spaces, less, h));
        }
        let output = crate::allocation::reovim_arena_alloc(arena, length + 1, false, h.allocation)
            .cast::<u8>();
        let mut position = 0;
        cursor = text;
        while *cursor != 0 {
            let part = special_text(&mut cursor, spaces, less, h);
            let size = crate::garray::string_len(part);
            ptr::copy_nonoverlapping(part, output.add(position), size);
            position += size;
        }
        *output.add(position) = 0;
        output
    }
}
unsafe fn special_buffer(mut text: *const u8, mut output: *mut u8, mut length: usize, h: &Host) {
    unsafe {
        while *text != 0 {
            let part = special_text(&mut text, false, false, h);
            let size = crate::garray::string_len(part);
            if length <= size {
                break;
            }
            ptr::copy_nonoverlapping(part, output, size);
            output = output.add(size);
            length -= size;
        }
        *output = 0;
    }
}
export!(reovim_str2special,(cursor:*mut *const u8,spaces:bool,less:bool)->*const u8,h,{special_text(cursor,spaces,less,h)});
export!(reovim_str2special_save,(text:*const u8,spaces:bool,less:bool)->*mut u8,h,{special_save(text,spaces,less,h)});
export!(reovim_str2special_arena,(text:*const u8,spaces:bool,less:bool,arena:*mut crate::allocation::Arena)->*mut u8,h,{special_arena(text,spaces,less,arena,h)});
export!(reovim_str2specialbuf,(text:*const u8,output:*mut u8,length:usize)->(),h,{special_buffer(text,output,length,h)});

unsafe fn set_kind(kind: *const u8, h: &Host) {
    unsafe {
        flush_external(h);
        *h.kind = kind;
        if !*h.append {
            *h.redirection_column = 0;
        }
    }
}
unsafe fn verbose_enter(h: &Host) {
    unsafe {
        if **h.verbose_file != 0 {
            *h.silent += 1;
        }
        if !*h.skip_verbose {
            if *h.kind != *h.verbose_kind {
                *h.previous_verbose_kind = *h.kind;
            }
            set_kind(c"verbose".as_ptr().cast(), h);
        }
        *h.skip_verbose = false;
    }
}
unsafe fn verbose_leave(h: &Host) {
    unsafe {
        if **h.verbose_file != 0 {
            *h.silent -= 1;
            if *h.silent < 0 {
                *h.silent = 0;
            }
        }
        if !(*h.previous_verbose_kind).is_null() {
            set_kind(*h.previous_verbose_kind, h);
            *h.previous_verbose_kind = ptr::null();
        }
    }
}
export!(reovim_msg_ext_set_kind,(kind:*const u8)->(),h,{set_kind(kind,h)});
export!(reovim_msg_ext_set_append,(append:bool)->(),h,{flush_external(h);*h.append=append;});
export!(reovim_msg_ext_set_trigger,(trigger:*const u8)->(),h,{flush_external(h);*h.trigger=trigger;});
export!(reovim_verbose_enter,()->(),h,{verbose_enter(h)});
export!(reovim_verbose_leave,()->(),h,{verbose_leave(h)});
export!(reovim_verbose_enter_scroll,()->(),h,{verbose_enter(h);if **h.verbose_file==0 {*h.scroll=1;}});
export!(reovim_verbose_leave_scroll,()->(),h,{verbose_leave(h);if **h.verbose_file==0 {*h.command_row= *h.message_row;}});

unsafe fn puts(text: *const u8, highlight: i32, history: bool, h: &Host) {
    unsafe {
        deliver(text, -1, highlight, history, h);
    }
}
unsafe fn cluster(text: *const u8, size: i32, bounded: bool, h: &Host) -> i32 {
    unsafe {
        crate::grapheme::reovim_cluster_len(
            text,
            size,
            bounded,
            h.breaks,
            *h.arabic != 0 && *h.bidi == 0,
        )
    }
}
pub(crate) unsafe fn translated(code: i32, byte: bool, h: &Host) -> *mut u8 {
    unsafe {
        let t = &*h.text;
        let uhex = *h.display_flags & h.uhex_mask != 0;
        if byte && code >= 128 {
            crate::text::reovim_text_nonprint(t.translate_buf, code, false, uhex);
            t.translate_buf
        } else {
            crate::text::reovim_text_translate(
                code,
                t.translate_buf,
                t.chartab,
                *t.initialized,
                false,
                uhex,
            )
        }
    }
}
unsafe fn unicode_cells(text: *const u8, h: &Host) -> i32 {
    unsafe {
        let o = &*h.options;
        let widths = (o.unicode_width_options)();
        crate::unicode::reovim_unicode_ptr2cells(text, &widths, o.unicode_property)
    }
}
unsafe fn string_cells(text: *const u8, h: &Host) -> i32 {
    unsafe {
        let o = &*h.options;
        let widths = (o.unicode_width_options)();
        crate::unicode::reovim_string_cells(
            text,
            usize::MAX,
            false,
            &widths,
            o.unicode_property,
            h.breaks,
            *h.arabic != 0 && *h.bidi == 0,
        ) as i32
    }
}
unsafe fn outtrans_len(
    text: *const u8,
    mut length: i32,
    highlight: i32,
    history: bool,
    h: &Host,
) -> i32 {
    unsafe {
        let mut result = 0;
        let mut cursor = text;
        let mut plain = text;
        let saved = *h.interrupt;
        *h.interrupt = false;
        if history {
            add_history(cursor, length, highlight, h);
        }
        if *h.silent == 0 && length > 0 && *h.message_row >= *h.command_row && *h.column == 0 {
            *h.clear_command = false;
            *h.mode_displayed = false;
        }
        loop {
            length -= 1;
            if length < 0 || *h.interrupt {
                break;
            }
            let size = cluster(cursor, length + 1, true, h);
            if size > 1 {
                let code = crate::utf8::reovim_utf_ptr2char(cursor);
                if crate::unicode::reovim_isprint(code, (*h.text).chartab) {
                    result += unicode_cells(cursor, h);
                } else {
                    if cursor > plain {
                        deliver(plain, cursor.offset_from(plain), highlight, history, h);
                    }
                    plain = cursor.add(size as usize);
                    puts(
                        translated(code, false, h),
                        if highlight == 0 {
                            h.highlights[0]
                        } else {
                            highlight
                        },
                        false,
                        h,
                    );
                    let o = &*h.options;
                    let widths = (o.unicode_width_options)();
                    result +=
                        crate::unicode::reovim_utf_char2cells(code, &widths, o.unicode_property);
                }
                length -= size - 1;
                cursor = cursor.add(size as usize);
            } else {
                let part = translated(i32::from(*cursor), true, h);
                if *part.add(1) != 0 {
                    if cursor > plain {
                        deliver(plain, cursor.offset_from(plain), highlight, history, h);
                    }
                    plain = cursor.add(1);
                    puts(
                        part,
                        if highlight == 0 {
                            h.highlights[0]
                        } else {
                            highlight
                        },
                        false,
                        h,
                    );
                    result += crate::garray::string_len(part) as i32;
                } else {
                    result += 1;
                }
                cursor = cursor.add(1);
            }
        }
        if (cursor > plain || plain == text) && !*h.interrupt {
            deliver(plain, cursor.offset_from(plain), highlight, history, h);
        }
        *h.interrupt |= saved;
        result
    }
}
unsafe fn put_character(code: i32, highlight: i32, h: &Host) {
    unsafe {
        let mut buffer = [0u8; 7];
        if code < 0 {
            let key = code.wrapping_neg();
            buffer[0] = 128;
            buffer[1] = key as u8;
            buffer[2] = (key >> 8) as u8;
        } else {
            let n = crate::unicode::reovim_utf_char2bytes(code, buffer.as_mut_ptr());
            buffer[n as usize] = 0;
        }
        puts(buffer.as_ptr(), highlight, false, h);
    }
}
unsafe fn out_number(number: i32, h: &Host) {
    unsafe {
        let mut buffer = [0u8; 20];
        let mut index = 19;
        let mut value = number.unsigned_abs();
        loop {
            index -= 1;
            buffer[index] = b'0' + (value % 10) as u8;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        if number < 0 {
            index -= 1;
            buffer[index] = b'-';
        }
        puts(buffer.as_ptr().add(index), 0, false, h);
    }
}
unsafe fn out_special(text: *const u8, spaces: bool, maximum: i32, h: &Host) -> i32 {
    unsafe {
        if text.is_null() {
            return 0;
        }
        let mut cursor = text;
        let mut result = 0;
        while *cursor != 0 {
            let mut part = if (cursor == text || *cursor.add(1) == 0) && *cursor == b' ' {
                cursor = cursor.add(1);
                c"<Space>".as_ptr().cast()
            } else {
                special_text(&mut cursor, spaces, false, h)
            };
            if *part != 0 && *part.add(1) == 0 {
                part = translated(i32::from(*part), true, h);
            }
            let cells = string_cells(part, h);
            if maximum > 0 && result + cells >= maximum {
                break;
            }
            puts(
                part,
                if cells > 1 && cluster(part, i32::MAX, false, h) <= 1 {
                    h.highlights[0]
                } else {
                    0
                },
                false,
                h,
            );
            result += cells;
        }
        result
    }
}
unsafe fn out_long(text: *const u8, highlight: i32, h: &Host) {
    unsafe {
        let length = crate::garray::string_len(text) as i32;
        let mut shown = length;
        let room = *h.columns - *h.column;
        if !*(*h.ui).extensions.add(4) && length > room && room >= 20 {
            shown = (room - 3) / 2;
            outtrans_len(text, shown, highlight, false, h);
            puts(c"...".as_ptr().cast(), h.highlights[0], false, h);
        }
        outtrans_len(
            text.add((length - shown) as usize),
            shown,
            highlight,
            false,
            h,
        );
    }
}
export!(reovim_msg_puts,(text:*const u8)->(),h,{puts(text,0,false,h)});
export!(reovim_msg_puts_hl,(text:*const u8,highlight:i32,history:bool)->(),h,{puts(text,highlight,history,h)});
export!(reovim_msg_puts_title,(text:*const u8)->(),h,{puts(text.add(usize::from(*(*h.ui).extensions.add(4) && *text==b'\n')),h.highlights[1],false,h)});
export!(reovim_msg_putchar,(code:i32)->(),h,{put_character(code,0,h)});
export!(reovim_msg_putchar_hl,(code:i32,highlight:i32)->(),h,{put_character(code,highlight,h)});
export!(reovim_msg_outnum,(number:i32)->(),h,{out_number(number,h)});
export!(reovim_msg_outtrans,(text:*const u8,highlight:i32,history:bool)->i32,h,{outtrans_len(text,crate::garray::string_len(text) as i32,highlight,history,h)});
export!(reovim_msg_outtrans_len,(text:*const u8,length:i32,highlight:i32,history:bool)->i32,h,{outtrans_len(text,length,highlight,history,h)});
export!(reovim_msg_outtrans_one,(text:*const u8,highlight:i32,history:bool)->*const u8,h,{let n=cluster(text,i32::MAX,false,h);if n>1 {outtrans_len(text,n,highlight,history,h);text.add(n as usize)}else {puts(translated(i32::from(*text),true,h),highlight,history,h);text.add(1)}});
export!(reovim_msg_outtrans_special,(text:*const u8,spaces:bool,maximum:i32)->i32,h,{out_special(text,spaces,maximum,h)});
export!(reovim_msg_outtrans_long,(text:*const u8,highlight:i32)->(),h,{out_long(text,highlight,h)});

unsafe fn empty_array() -> crate::decoration::ApiArray {
    crate::decoration::ApiArray {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}
unsafe fn array_push(
    array: *mut crate::decoration::ApiArray,
    value: crate::decoration::ApiObject,
    h: &Host,
) {
    unsafe {
        if (*array).size == (*array).capacity {
            (*array).capacity = if (*array).capacity == 0 {
                8
            } else {
                (*array).capacity * 2
            };
            (*array).items = ((*h.allocation).realloc)(
                (*array).items.cast(),
                (*array).capacity * core::mem::size_of::<crate::decoration::ApiObject>(),
            )
            .cast();
        }
        (*array).items.add((*array).size).write(value);
        (*array).size += 1;
    }
}
unsafe fn integer(value: i64) -> crate::decoration::ApiObject {
    crate::decoration::ApiObject {
        kind: 2,
        data: crate::decoration::ApiData { integer: value },
    }
}
unsafe fn api_string(text: *const u8) -> ApiString {
    unsafe {
        ApiString {
            data: text.cast_mut(),
            size: if text.is_null() {
                0
            } else {
                crate::garray::string_len(text)
            },
        }
    }
}
unsafe fn init_chunks(h: &Host) -> *mut crate::decoration::ApiArray {
    unsafe {
        let previous = *h.chunks;
        *h.chunks =
            ((*h.allocation).calloc)(1, core::mem::size_of::<crate::decoration::ApiArray>()).cast();
        *h.column = 0;
        previous
    }
}
unsafe fn emit_chunk(h: &Host) {
    unsafe {
        if (*h.chunks).is_null() {
            init_chunks(h);
        }
        if *h.last_attribute == -1 {
            return;
        }
        let mut chunk = empty_array();
        array_push(&mut chunk, integer(i64::from(*h.last_attribute)), h);
        *h.last_attribute = -1;
        let ga = h.last_chunk;
        let text = ApiString {
            data: (*ga).data,
            size: (*ga).len as usize,
        };
        (*ga).data = ptr::null_mut();
        (*ga).len = 0;
        (*ga).maxlen = 0;
        array_push(
            &mut chunk,
            crate::decoration::ApiObject {
                kind: 4,
                data: crate::decoration::ApiData { string: text },
            },
            h,
        );
        array_push(&mut chunk, integer(i64::from(*h.last_highlight)), h);
        array_push(
            *h.chunks,
            crate::decoration::ApiObject {
                kind: 5,
                data: crate::decoration::ApiData { array: chunk },
            },
            h,
        );
    }
}
unsafe fn flush_external(h: &Host) {
    unsafe {
        if !*(*h.ui).extensions.add(4) {
            *h.kind = ptr::null();
            return;
        }
        if *h.skip_flush {
            return;
        }
        emit_chunk(h);
        if (**h.chunks).size > 0 {
            let previous = init_chunks(h);
            retired::ui_call_msg_show(
                api_string(*h.kind),
                *previous,
                *h.overwrite,
                *h.history_added,
                *h.append,
                *h.message_id,
                api_string(*h.trigger),
            );
            if *h.history_added {
                retired::reovim_api_direct_api_free_array(*previous);
            } else {
                let mut message = Highlighted {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                };
                for i in 0..(*previous).size {
                    let chunk = (*(*previous).items.add(i)).data.array.items;
                    if message.size == message.capacity {
                        message.capacity = if message.capacity == 0 {
                            8
                        } else {
                            message.capacity * 2
                        };
                        message.items = ((*h.allocation).realloc)(
                            message.items.cast(),
                            message.capacity * core::mem::size_of::<Chunk>(),
                        )
                        .cast();
                    }
                    message.items.add(message.size).write(Chunk {
                        text: (*chunk.add(1)).data.string,
                        highlight: (*chunk.add(2)).data.integer as i32,
                    });
                    message.size += 1;
                    ((*h.allocation).free)(chunk.cast());
                }
                ((*h.allocation).free)((*previous).items.cast());
                add_highlighted(message, true, h);
            }
            ((*h.allocation).free)(previous.cast());
            *h.overwrite = false;
            *h.history_added = false;
            *h.append = false;
            *h.kind = ptr::null();
            *h.next_id += i64::from((*h.message_id).data.integer == *h.next_id);
            *h.message_id = integer(*h.next_id);
        }
    }
}
unsafe fn flush_showmode(h: &Host) {
    unsafe {
        if *(*h.ui).extensions.add(4) && (*h.last_attribute != -1 || *h.showmode_clear) {
            *h.showmode_clear = *h.last_attribute != -1;
            emit_chunk(h);
            let previous = init_chunks(h);
            retired::ui_call_msg_showmode(*previous);
            retired::reovim_api_direct_api_free_array(*previous);
            ((*h.allocation).free)(previous.cast());
        }
    }
}
unsafe fn use_printf(h: &Host) -> bool {
    unsafe { !*h.embedded && *(*h.ui).count == 0 && !*(*h.ui).extensions.add(4) }
}
unsafe fn deliver(text: *const u8, length: isize, highlight: i32, history: bool, h: &Host) {
    unsafe {
        debug_assert!(length < 0 || !(0..length as usize).any(|i| *text.add(i) == 0));
        redirect(text, length, h);
        if *h.silent != 0 || *text == 0 {
            if *text == 0 && *(*h.ui).extensions.add(4) {
                flush_external(h);
                retired::ui_call_msg_show(
                    api_string(c"empty".as_ptr().cast()),
                    empty_array(),
                    false,
                    false,
                    false,
                    integer(-1),
                    ApiString {
                        data: ptr::null_mut(),
                        size: 0,
                    },
                );
                *h.command_drawn = false;
            }
            return;
        }
        if history {
            add_history(text, length as i32, highlight, h);
        }
        let overflow =
            !*(*h.ui).extensions.add(4) && *h.scrolled > i32::from(*h.command_height == 0);
        if overflow && !*h.scrolled_ignore && !(*text == b'\r' && *text.add(1) == 0) {
            *h.wait_return = true;
        }
        *h.did_any = true;
        if use_printf(h) {
            let column = *h.column;
            console(text, length, h);
            if *h.headless {
                *h.column = column;
            }
        }
        if !use_printf(h) || (*h.headless && !(*h.default_grid).chars.is_null()) {
            display(text, length as i32, highlight, false, h);
        }
        *h.file_info = false;
    }
}
export!(reovim_msg_ext_init_chunks,()->*mut crate::decoration::ApiArray,h,{init_chunks(h)});
export!(reovim_msg_ext_emit_chunk,()->(),h,{emit_chunk(h)});
export!(reovim_msg_ext_ui_flush,()->(),h,{flush_external(h)});
export!(reovim_msg_ext_flush_showmode,()->(),h,{flush_showmode(h)});
export!(reovim_msg_puts_len,(text:*const u8,length:isize,highlight:i32,history:bool)->(),h,{deliver(text,length,highlight,history,h)});
export!(reovim_msg_use_printf,()->i32,h,{i32::from(use_printf(h))});

unsafe fn verbose_open(h: &Host) -> i32 {
    unsafe {
        if (*h.verbose_stream).is_null() && !*h.verbose_opened {
            *h.verbose_opened = true;
            *h.verbose_stream = retired::os_fopen(*h.verbose_file, c"a".as_ptr().cast());
            if (*h.verbose_stream).is_null() {
                typed_error(
                    (&raw const retired::e_notopen).cast(),
                    *h.verbose_file,
                    false,
                    h,
                );
                return 0;
            }
        }
        1
    }
}
unsafe fn verbose_stop(h: &Host) {
    unsafe {
        if !(*h.verbose_stream).is_null() {
            retired::fclose(*h.verbose_stream);
            *h.verbose_stream = ptr::null_mut();
        }
        *h.verbose_opened = false;
    }
}
unsafe fn redirecting(h: &Host) -> bool {
    unsafe {
        !(*h.redirect_file).is_null()
            || **h.verbose_file != 0
            || *h.redirect_register != 0
            || *h.redirect_variable
            || !(*h.capture).is_null()
    }
}
unsafe fn redirect(text: *const u8, maximum: isize, h: &Host) {
    unsafe {
        if maximum == 0 || *h.redirect_off {
            return;
        }
        if **h.verbose_file != 0 && (*h.verbose_stream).is_null() {
            verbose_open(h);
        }
        if !redirecting(h) {
            return;
        }
        let mut cursor = text;
        if *cursor != b'\n' && *cursor != b'\r' {
            while *h.redirection_column < *h.column {
                if !(*h.capture).is_null() {
                    crate::garray::reovim_ga_concat_len(
                        h.arrays,
                        *h.capture,
                        c" ".as_ptr().cast(),
                        1,
                    );
                }
                if *h.redirect_register != 0 {
                    crate::input::register::reovim_write_reg_contents(
                        *h.redirect_register,
                        c" ".as_ptr().cast(),
                        1,
                        1,
                        h.registers,
                    );
                } else if *h.redirect_variable {
                    crate::value::expression::evaluator::parser::reovim_var_redir_str(
                        h.evaluator,
                        c" ".as_ptr().cast(),
                        -1,
                    );
                } else if !(*h.redirect_file).is_null() {
                    retired::fputs(c" ".as_ptr().cast(), *h.redirect_file);
                }
                if !(*h.verbose_stream).is_null() {
                    retired::fputs(c" ".as_ptr().cast(), *h.verbose_stream);
                }
                *h.redirection_column += 1;
            }
        }
        let length = if maximum == -1 {
            crate::garray::string_len(cursor)
        } else {
            maximum as usize
        };
        if !(*h.capture).is_null() {
            crate::garray::reovim_ga_concat_len(h.arrays, *h.capture, text, length);
        }
        if *h.redirect_register != 0 {
            crate::input::register::reovim_write_reg_contents(
                *h.redirect_register,
                cursor,
                length as isize,
                1,
                h.registers,
            );
        }
        if *h.redirect_variable {
            crate::value::expression::evaluator::parser::reovim_var_redir_str(
                h.evaluator,
                cursor,
                maximum as i32,
            );
        }
        while *cursor != 0 && (maximum < 0 || (cursor.offset_from(text) as i32 as isize) < maximum)
        {
            if *h.redirect_register == 0
                && !*h.redirect_variable
                && (*h.capture).is_null()
                && !(*h.redirect_file).is_null()
            {
                retired::fputc((*cursor as i8) as i32, *h.redirect_file);
            }
            if !(*h.verbose_stream).is_null() {
                retired::fputc((*cursor as i8) as i32, *h.verbose_stream);
            }
            if *cursor == b'\r' || *cursor == b'\n' {
                *h.redirection_column = 0;
            } else if *cursor == b'\t' {
                *h.redirection_column += 8 - *h.redirection_column % 8;
            } else {
                *h.redirection_column += 1;
            }
            cursor = cursor.add(1);
        }
        if *h.silent != 0 {
            *h.column = *h.redirection_column;
        }
    }
}
unsafe fn console(text: *const u8, maximum: isize, h: &Host) {
    unsafe {
        if (*h.print_callback).kind != 0 {
            let mut argument = crate::value::Value {
                kind: 2,
                lock: 0,
                data: crate::value::Payload {
                    string: text.cast_mut(),
                },
            };
            let mut result = crate::value::Value {
                kind: 0,
                lock: 0,
                data: crate::value::Payload { number: 0 },
            };
            crate::value::expression::evaluator::reovim_callback_call(
                h.evaluator,
                h.print_callback,
                1,
                &mut argument,
                &mut result,
            );
            let cleared =
                crate::value::control::reovim_value_clear_full(h.value_control, &mut result);
            debug_assert_eq!(cleared, 1);
            return;
        }
        let mut cursor = text;
        while (maximum < 0 || cursor.offset_from(text) < maximum) && *cursor != 0 {
            let length = crate::utf8::byte_length(cursor, usize::MAX);
            if !(*h.silent_mode && *h.verbose_level == 0) {
                let mut buffer = [0u8; 7];
                let offset = usize::from(
                    *cursor == b'\n' && !*h.information && !*h.silent_mode && !*h.headless,
                );
                if offset != 0 {
                    buffer[0] = b'\r';
                }
                ptr::copy_nonoverlapping(cursor, buffer.as_mut_ptr().add(offset), length);
                buffer[offset + length] = 0;
                retired::fputs(
                    buffer.as_ptr(),
                    if *h.information {
                        *h.standard_out
                    } else {
                        *h.standard_error
                    },
                );
            }
            let code = crate::utf8::reovim_utf_ptr2char(cursor);
            let o = &*h.options;
            let width = (o.unicode_width_options)();
            let cells = crate::unicode::reovim_utf_char2cells(code, &width, o.unicode_property);
            if *cursor == b'\r' || *cursor == b'\n' {
                *h.column = 0;
                *h.did_out = false;
            } else {
                *h.column += cells;
                *h.did_out = true;
            }
            cursor = cursor.add(length);
        }
    }
}
export!(reovim_verbose_open,()->i32,h,{verbose_open(h)});
export!(reovim_verbose_stop,()->(),h,{verbose_stop(h)});
export!(reovim_redirecting,()->i32,h,{i32::from(redirecting(h))});
export!(reovim_redir_write,(text:*const u8,maximum:isize)->(),h,{redirect(text,maximum,h)});
export!(reovim_msg_puts_printf,(text:*const u8,maximum:isize)->(),h,{console(text,maximum,h)});

unsafe fn grid_highlight(h: &Host) -> i32 {
    unsafe { *(*(*h.grids).default_hl).add(retired::HLF_MSG as usize) }
}
unsafe fn position_event(row: i32, scrolled: bool, h: &Host) {
    unsafe {
        let g = (*h.grids).message_grid;
        let window = *(*(*h.grids).windows).current_win;
        let separator = window
            .cast::<u8>()
            .add(retired::OFF_WIN_MSGSEP)
            .cast::<u32>()
            .read();
        let mut bytes = [0u8; 32];
        let size = crate::grid::controller::abi::reovim_grid_schar_get(
            bytes.as_mut_ptr(),
            separator,
            h.grids,
        );
        retired::ui_call_msg_set_pos(
            i64::from((*g).handle),
            i64::from(row),
            scrolled,
            ApiString {
                data: bytes.as_mut_ptr(),
                size,
            },
            i64::from((*g).zindex),
            (*g).comp_index as i32 as i64,
        );
        (*g).pending_comp_index_update = false;
    }
}
unsafe fn set_position(row: i32, scrolled: bool, h: &Host) {
    unsafe {
        let g = (*h.grids).message_grid;
        if !(*g).throttled {
            position_event(row, scrolled, h);
            *h.position_flushed = row;
        }
        *h.position = row;
        if !(*g).chars.is_null() {
            (*h.view).row = -row;
        }
    }
}
unsafe fn use_grid(h: &Host) -> bool {
    unsafe { !(*h.default_grid).chars.is_null() && !*(*h.ui).extensions.add(4) }
}
unsafe fn validate_grid(h: &Host) {
    unsafe {
        let g = (*h.grids).message_grid;
        crate::grid::controller::abi::reovim_grid_grid_assign_handle(g, h.grids);
        let allocate = use_grid(h);
        let maximum = *h.rows - *h.command_height as i32;
        if allocate && ((*g).rows != *h.rows || (*g).cols != *h.columns || (*g).chars.is_null()) {
            crate::grid::controller::abi::reovim_grid_grid_alloc(
                g, *h.rows, *h.columns, false, true, h.grids,
            );
            (*g).zindex = retired::K_ZINDEX_MESSAGES;
            ((*h.allocation).free)((*g).dirty_col.cast());
            (*g).dirty_col =
                ((*h.allocation).calloc)(*h.rows as usize, core::mem::size_of::<i32>()).cast();
            let position = if *h.state & retired::MODE_ASKMORE != 0 {
                0
            } else {
                (maximum - *h.scrolled).max(0)
            };
            (*g).throttled = false;
            set_position(position, *h.scrolled != 0, h);
            crate::compositor::reovim_ui_comp_put_grid(
                g,
                position,
                0,
                (*g).rows,
                (*g).cols,
                false,
                true,
                h.compositor,
            );
            ((*h.grids).resize)(
                i64::from((*g).handle),
                i64::from((*g).cols),
                i64::from((*g).rows),
            );
            *h.scrolled_flushed = *h.scrolled;
            (*g).mouse_enabled = false;
            (*h.view).target = g;
        } else if !allocate && !(*g).chars.is_null() {
            crate::compositor::reovim_ui_comp_remove_grid(g, h.compositor);
            crate::grid::controller::abi::reovim_grid_grid_free(g, h.grids);
            ((*h.allocation).free)((*g).dirty_col.cast());
            (*g).dirty_col = ptr::null_mut();
            retired::ui_call_grid_destroy(i64::from((*g).handle));
            (*g).throttled = false;
            (*h.view).row = 0;
            (*h.view).target = (*h.grids).default;
            *h.redraw_command = true;
        } else if !(*g).chars.is_null() && *h.scrolled == 0 && *h.position != maximum {
            let diff = *h.position - maximum;
            set_position(maximum, false, h);
            if diff > 0 {
                crate::grid::controller::abi::reovim_grid_grid_clear(
                    h.view,
                    *h.rows - diff,
                    *h.rows,
                    0,
                    *h.columns,
                    grid_highlight(h),
                    h.grids,
                );
            }
        }
        if !(*g).chars.is_null() && *h.scrolled == 0 && *h.command_row < *h.position {
            *h.command_row = *h.position;
        }
    }
}
unsafe fn scroll_size(h: &Host) -> i32 {
    unsafe {
        *h.scrolled + *h.command_height as i32 + i32::from(*h.command_height > 0 || *h.scrolled > 1)
    }
}
unsafe fn throttle(h: &Host) -> bool {
    unsafe { use_grid(h) && *h.redraw_flags & retired::K_OPT_RDB_FLAG_NOTHROTTLE == 0 }
}
unsafe fn scroll_up(may_throttle: bool, zero: bool, h: &Host) {
    unsafe {
        let g = (*h.grids).message_grid;
        if may_throttle && throttle(h) {
            (*g).throttled = true;
        }
        *h.did_scroll = true;
        if *h.position > 0 {
            set_position(*h.position - 1, !zero, h);
            if zero && !(*g).chars.is_null() {
                crate::grid::controller::abi::reovim_grid_grid_clear_line(
                    g,
                    *(*g).line_offset,
                    (*g).cols,
                    false,
                    h.grids,
                );
            }
        } else {
            crate::grid::controller::abi::reovim_grid_grid_del_lines(
                g,
                0,
                1,
                (*g).rows,
                0,
                (*g).cols,
                h.grids,
            );
            ptr::copy(
                (*g).dirty_col.add(1),
                (*g).dirty_col,
                ((*g).rows - 1) as usize,
            );
            *(*g).dirty_col.add(((*g).rows - 1) as usize) = 0;
        }
        crate::grid::controller::abi::reovim_grid_grid_clear(
            h.view,
            *h.rows - 1,
            *h.rows,
            0,
            *h.columns,
            grid_highlight(h),
            h.grids,
        );
    }
}
unsafe fn scroll_flush(h: &Host) {
    unsafe {
        let g = (*h.grids).message_grid;
        if (*g).throttled {
            (*g).throttled = false;
            let position_delta = *h.position_flushed - *h.position;
            debug_assert!(position_delta >= 0);
            let delta = (*h.scrolled - *h.scrolled_flushed).min((*g).rows);
            if position_delta > 0 {
                position_event(*h.position, true, h);
            }
            let scroll = delta - position_delta - *h.scroll_discount;
            debug_assert!(scroll >= 0);
            if scroll > 0 && *h.position == 0 {
                ((*h.grids).scroll)(
                    i64::from((*g).handle),
                    0,
                    i64::from(*h.rows),
                    0,
                    i64::from(*h.columns),
                    i64::from(scroll),
                    0,
                );
            }
            for i in (*h.rows - delta.max(1)).max(0)..*h.rows {
                let row = i - *h.position;
                debug_assert!(row >= 0);
                crate::ui::reovim_ui_line(
                    g.cast(),
                    row,
                    false,
                    0,
                    *(*g).dirty_col.add(row as usize),
                    (*g).cols,
                    grid_highlight(h),
                    false,
                    h.ui,
                );
                *(*g).dirty_col.add(row as usize) = 0;
            }
        }
        *h.scrolled_flushed = *h.scrolled;
        *h.scroll_discount = 0;
        *h.position_flushed = *h.position;
    }
}
unsafe fn reset_scroll(h: &Host) {
    unsafe {
        if *(*h.ui).extensions.add(4) {
            return;
        }
        let g = (*h.grids).message_grid;
        (*g).throttled = false;
        set_position(*h.rows - *h.command_height as i32, false, h);
        *h.clear_command = true;
        if !(*g).chars.is_null() {
            for i in 0..scroll_size(h).min((*g).rows) {
                crate::grid::controller::abi::reovim_grid_grid_clear_line(
                    g,
                    *(*g).line_offset.add(i as usize),
                    (*g).cols,
                    false,
                    h.grids,
                );
            }
        }
        *h.scrolled = 0;
        *h.scrolled_flushed = 0;
        *h.scroll_discount = 0;
    }
}
export!(reovim_ui_ext_msg_set_pos,(row:i32,scrolled:bool)->(),h,{position_event(row,scrolled,h)});
export!(reovim_msg_grid_set_pos,(row:i32,scrolled:bool)->(),h,{set_position(row,scrolled,h)});
export!(reovim_msg_use_grid,()->bool,h,{use_grid(h)});
export!(reovim_msg_grid_validate,()->(),h,{validate_grid(h)});
export!(reovim_msg_line_flush,()->(),h,{line_flush(h)});
export!(reovim_msg_cursor_goto,(row:i32,col:i32)->(),h,{cursor_goto(row,col,h)});
export!(reovim_msg_scrollsize,()->i32,h,{scroll_size(h)});
export!(reovim_msg_do_throttle,()->bool,h,{throttle(h)});
export!(reovim_msg_scroll_up,(may_throttle:bool,zero:bool)->(),h,{scroll_up(may_throttle,zero,h)});
export!(reovim_msg_scroll_flush,()->(),h,{scroll_flush(h)});
export!(reovim_msg_reset_scroll,()->(),h,{reset_scroll(h)});
export!(reovim_msg_ui_refresh,()->(),h,{let g=(*h.grids).message_grid;if *(*h.ui).extensions.add(6) && !(*g).chars.is_null() {((*h.grids).resize)(i64::from((*g).handle),i64::from((*g).cols),i64::from((*g).rows));position_event(*h.position,*h.scrolled!=0,h);}});
export!(reovim_msg_ui_flush,()->(),h,{let g=(*h.grids).message_grid;if *(*h.ui).extensions.add(6) && !(*g).chars.is_null() && (*g).pending_comp_index_update {position_event(*h.position,*h.scrolled!=0,h);}});

unsafe fn line_flush(h: &Host) {
    unsafe {
        if *h.command_rightleft {
            crate::grid::controller::abi::reovim_grid_grid_line_mirror(
                (*(*h.grids).message_grid).cols,
                h.grids,
            );
        }
        crate::grid::controller::abi::reovim_grid_grid_line_flush_if_valid_row(h.grids);
    }
}
unsafe fn cursor_goto(row: i32, col: i32, h: &Host) {
    unsafe {
        let mut row = row;
        let mut col = if *h.command_rightleft {
            *h.columns - 1 - col
        } else {
            col
        };
        let grid = crate::grid::controller::abi::reovim_grid_grid_adjust(
            h.view, &mut row, &mut col, h.grids,
        );
        crate::ui::reovim_ui_grid_cursor_goto((*grid).handle, row, col, h.ui);
    }
}
unsafe fn check(h: &Host) {
    unsafe {
        if !*(*h.ui).extensions.add(4)
            && *h.message_row == *h.rows - 1
            && *h.column >= *h.ruler_column
        {
            *h.wait_return = true;
            *h.redraw_command = true;
        }
    }
}
unsafe fn display(text: *const u8, mut maximum: i32, highlight: i32, recurse: bool, h: &Host) {
    unsafe {
        let mut cursor = text;
        let mut saved_text = text;
        let mut saved_column = *h.column;
        let attr = if highlight != 0 {
            crate::highlight_group::boundary::reovim_group_syn_id2attr(highlight, h.groups)
        } else {
            0
        };
        *h.did_wait = false;
        if *(*h.ui).extensions.add(4) {
            if attr != *h.last_attribute {
                emit_chunk(h);
                *h.last_attribute = attr;
                *h.last_highlight = highlight;
            }
            let mut len = 0;
            while (maximum < 0 || len < maximum as usize) && *text.add(len) != 0 {
                len += 1;
            }
            crate::garray::concat(h.arrays, h.last_chunk, text, len);
            let mut last = None;
            for i in 0..len {
                if *text.add(i) == b'\n' {
                    last = Some(i);
                }
            }
            if let Some(i) = last {
                maximum -= i as i32;
            }
            let tail = last.map_or(text, |i| text.add(i + 1));
            let o = &*h.options;
            let width = (o.unicode_width_options)();
            let col = crate::unicode::reovim_string_cells(
                tail,
                maximum as usize,
                maximum >= 0,
                &width,
                o.unicode_property,
                h.breaks,
                *h.arabic != 0 && *h.bidi == 0,
            ) as i32;
            *h.column = if last.is_some() { 0 } else { *h.column } + col;
            return;
        }
        let print_attr = crate::highlight::core::hl_combine_attr(
            grid_highlight(h),
            attr,
            &*(*h.grids).highlight,
        );
        validate_grid(h);
        *h.command_drawn = *h.redrawing_command;
        let mut pending = -1;
        loop {
            if *h.column >= *h.columns {
                if *h.more != 0 && !recurse {
                    store_scroll(&mut saved_text, cursor, highlight, &mut saved_column, 1, h);
                }
                if *h.no_more && *h.lines_left == 0 {
                    break;
                }
                *h.column = 0;
                *h.message_row += 1;
                *h.did_out = false;
            }
            if *h.message_row >= *h.rows {
                *h.message_row = *h.rows - 1;
                if *h.no_more && *h.lines_left == 0 {
                    break;
                }
                if !recurse {
                    if pending >= 0 {
                        line_flush(h);
                        pending = -1;
                    }
                    scroll_up(true, false, h);
                    increment_scrolled(h);
                    *h.wait_return = true;
                    *h.redraw_command = true;
                    if *h.command_row > 0 && !*h.exmode {
                        *h.command_row -= 1;
                    }
                    if *h.lines_left > 0 {
                        *h.lines_left -= 1;
                    }
                    if *h.more != 0
                        && *h.lines_left == 0
                        && *h.state != retired::MODE_HITRETURN
                        && !*h.no_more
                        && !*h.exmode
                    {
                        if more_prompt(0, h) {
                            cursor = *h.confirm_buttons;
                        }
                        if *h.quit_more {
                            return;
                        }
                    }
                }
            }
            if !((maximum < 0
                || (cursor.addr().wrapping_sub(text.addr()) as isize) < maximum as isize)
                && *cursor != 0)
            {
                break;
            }
            if *h.message_row != pending && (*cursor >= 0x20 || *cursor == b'\t') {
                if pending >= 0 {
                    line_flush(h);
                }
                crate::grid::controller::abi::reovim_grid_grid_line_start(
                    h.view,
                    *h.message_row,
                    h.grids,
                );
                pending = *h.message_row;
            }
            if *cursor >= 0x20 {
                let o = &*h.options;
                let width = (o.unicode_width_options)();
                let mut cells =
                    crate::unicode::reovim_unicode_ptr2cells(cursor, &width, o.unicode_property);
                let len = cluster(
                    cursor,
                    if maximum >= 0 {
                        maximum - (cursor.addr().wrapping_sub(text.addr()) as isize) as i32
                    } else {
                        0
                    },
                    maximum >= 0,
                    h,
                );
                if cells > 1 && *h.column == *h.columns - 1 {
                    let attr = *(*(*h.grids).default_hl).add(retired::HLF_AT as usize);
                    crate::grid::controller::abi::reovim_grid_grid_line_puts(
                        *h.column,
                        c">".as_ptr().cast(),
                        1,
                        attr,
                        h.grids,
                    );
                    cells = 1;
                } else {
                    crate::grid::controller::abi::reovim_grid_grid_line_puts(
                        *h.column, cursor, len, print_attr, h.grids,
                    );
                    cursor = cursor.add(len as usize);
                }
                *h.did_out = true;
                *h.column += cells;
            } else {
                let code = *cursor;
                cursor = cursor.add(1);
                match code {
                    b'\n' => {
                        *h.did_out = false;
                        *h.column = 0;
                        *h.message_row += 1;
                        if *h.more != 0 && !recurse {
                            store_scroll(
                                &mut saved_text,
                                cursor,
                                highlight,
                                &mut saved_column,
                                1,
                                h,
                            );
                        }
                    }
                    b'\r' => *h.column = 0,
                    8 => {
                        if *h.column != 0 {
                            *h.column -= 1;
                        }
                    }
                    b'\t' => loop {
                        crate::grid::controller::abi::reovim_grid_grid_line_puts(
                            *h.column,
                            c" ".as_ptr().cast(),
                            1,
                            print_attr,
                            h.grids,
                        );
                        *h.column += 1;
                        if *h.column == *h.columns || *h.column & 7 == 0 {
                            break;
                        }
                    },
                    7 => crate::ui::reovim_vim_beep(h.shell_bell, h.ui),
                    _ => {}
                }
            }
        }
        if pending >= 0 {
            line_flush(h);
        }
        cursor_goto(*h.message_row, *h.column, h);
        if *h.more != 0 && !recurse {
            store_scroll(&mut saved_text, cursor, highlight, &mut saved_column, 0, h);
        }
        check(h);
    }
}
export!(reovim_msg_puts_display,(text:*const u8,maximum:i32,highlight:i32,recurse:i32)->(),h,{display(text,maximum,highlight,recurse!=0,h)});
export!(reovim_msg_check,()->(),h,{check(h)});

unsafe fn clear_eos(h: &Host) {
    unsafe {
        if *(*h.ui).extensions.add(4) {
            return;
        }
        let start = if *h.command_rightleft { 0 } else { *h.column };
        let end = if *h.command_rightleft {
            *h.columns - *h.column
        } else {
            *h.columns
        };
        if !(*(*h.grids).message_grid).chars.is_null() && *h.message_row < *h.position {
            validate_grid(h);
            if *h.message_row < *h.position {
                *h.message_row = *h.position;
            }
        }
        crate::grid::controller::abi::reovim_grid_grid_clear(
            h.view,
            *h.message_row,
            *h.message_row + 1,
            start,
            end,
            grid_highlight(h),
            h.grids,
        );
        crate::grid::controller::abi::reovim_grid_grid_clear(
            h.view,
            *h.message_row + 1,
            *h.rows,
            0,
            *h.columns,
            grid_highlight(h),
            h.grids,
        );
        *h.redraw_command = true;
        if *h.message_row < *h.rows - 1 || *h.column == 0 {
            *h.clear_command = false;
            *h.mode_displayed = false;
            *h.command_drawn = false;
        }
    }
}
unsafe fn keep_message(text: *const u8, highlight: i32, h: &Host) {
    unsafe {
        if *(*h.ui).extensions.add(4) {
            return;
        }
        ((*h.allocation).free)((*h.kept).cast());
        *h.kept = if !text.is_null() && *h.silent == 0 {
            let len = crate::garray::string_len(text) + 1;
            let copy = ((*h.allocation).malloc)(len).cast::<u8>();
            ptr::copy_nonoverlapping(text, copy, len);
            copy
        } else {
            ptr::null_mut()
        };
        *h.kept_more = false;
        *h.kept_highlight = highlight;
    }
}
unsafe fn display_scroll_line(row: i32, mut chunk: *mut Scroll, h: &Host) -> *mut Scroll {
    unsafe {
        loop {
            *h.message_row = row;
            *h.column = (*chunk).column;
            display(
                ptr::addr_of!((*chunk).text).cast(),
                -1,
                (*chunk).highlight,
                true,
                h,
            );
            if (*chunk).eol != 0 || (*chunk).next.is_null() {
                break;
            }
            chunk = (*chunk).next;
        }
        (*chunk).next
    }
}
export!(reovim_msg_clr_eos_force,()->(),h,{clear_eos(h)});
export!(reovim_msg_clr_eos,()->(),h,{if *h.silent==0 {clear_eos(h);}});
export!(reovim_msg_clr_cmdline,()->(),h,{*h.message_row= *h.command_row;*h.column=0;clear_eos(h);});
export!(reovim_msg_starthere,()->(),h,{*h.lines_left= *h.command_row;*h.did_any=false;});
export!(reovim_msg_advance,(column:i32)->(),h,{if *h.silent!=0 {*h.column=column;}else{let target=column.min(*h.columns-1);loop {if *h.column>=target {break;}put_character(32,0,h);}}});
export!(reovim_set_keep_msg,(text:*const u8,highlight:i32)->(),h,{keep_message(text,highlight,h)});
export!(reovim_msg_id_exists,(id:i64)->bool,h,{id>0 && id<*h.next_id});
export!(reovim_disp_sb_line,(row:i32,chunk:*mut Scroll)->*mut Scroll,h,{display_scroll_line(row,chunk,h)});

unsafe fn more_message(full: bool, h: &Host) {
    unsafe {
        let attr = *(*(*h.grids).default_hl).add(retired::HLF_M as usize);
        let attr = crate::highlight::core::hl_combine_attr(
            grid_highlight(h),
            attr,
            &*(*h.grids).highlight,
        );
        crate::grid::controller::abi::reovim_grid_grid_line_start(h.view, *h.rows - 1, h.grids);
        let mut len = crate::grid::controller::abi::reovim_grid_grid_line_puts(
            0,
            (crate::input::prompt::prompt_hf::translate)(c"-- More --".as_ptr().cast()),
            -1,
            attr,
            h.grids,
        );
        if full {
            len += crate::grid::controller::abi::reovim_grid_grid_line_puts(
                len,
                (crate::input::prompt::prompt_hf::translate)(
                    c" SPACE/d/j: screen/page/line down, b/u/k: up, q: quit "
                        .as_ptr()
                        .cast(),
                ),
                -1,
                attr,
                h.grids,
            );
        }
        crate::grid::controller::abi::reovim_grid_grid_line_cursor_goto(len, h.grids);
        crate::grid::controller::abi::reovim_grid_grid_line_flush(h.grids);
    }
}
unsafe fn pager_clear(start: i32, end: i32, h: &Host) {
    unsafe {
        crate::grid::controller::abi::reovim_grid_grid_clear(
            h.view,
            start,
            end,
            0,
            *h.columns,
            grid_highlight(h),
            h.grids,
        );
    }
}
unsafe fn more_prompt(typed: i32, h: &Host) -> bool {
    unsafe {
        let old_state = *h.state;
        let no_input = *h.headless && !*h.embedded && *(*h.ui).count == 0;
        if no_input || *h.pager_entered || (*h.state == retired::MODE_HITRETURN && typed == 0) {
            return false;
        }
        *h.pager_entered = true;
        let mut used = typed;
        let mut result = false;
        let mut redraw = false;
        let mut last = ptr::null_mut::<Scroll>();
        if typed == i32::from(b'G') {
            last = line_start(*h.scroll_last);
            let mut i = 0;
            while i < *h.rows - 2 && !last.is_null() && !(*last).previous.is_null() {
                last = line_start((*last).previous);
                i += 1;
            }
        }
        *h.state = retired::MODE_ASKMORE;
        (*h.prompt_input).set_mouse();
        if typed == 0 {
            more_message(false, h);
        }
        loop {
            let code = if used != 0 {
                let c = used;
                used = 0;
                c
            } else {
                crate::input::prompt::reovim_get_keystroke(*h.resize_events, h.prompt_input)
            };
            let mut scroll;
            if code == 8
                || code == retired::PAGER_KEYS[0]
                || code == i32::from(b'k')
                || code == retired::PAGER_KEYS[1]
            {
                scroll = -1;
            } else if code == 13
                || code == 10
                || code == i32::from(b'j')
                || code == retired::PAGER_KEYS[2]
            {
                scroll = 1;
            } else if code == i32::from(b'u') {
                scroll = -(*h.rows / 2);
            } else if code == i32::from(b'd') {
                scroll = *h.rows / 2;
            } else if code == i32::from(b'b') || code == 2 || code == retired::PAGER_KEYS[3] {
                scroll = -(*h.rows - 1);
            } else if code == 32
                || code == i32::from(b'f')
                || code == 6
                || code == retired::PAGER_KEYS[4]
                || code == retired::PAGER_KEYS[5]
            {
                scroll = *h.rows - 1;
            } else if code == i32::from(b'g') {
                scroll = -999999;
            } else if code == i32::from(b'G') {
                scroll = 999999;
                *h.lines_left = 999999;
            } else if code == i32::from(b':') || code == i32::from(b'q') || code == 3 || code == 27
            {
                scroll = 0;
                if code == i32::from(b':') && *h.confirm_used == 0 {
                    crate::input::buffer::reovim_typeahead_noflush(
                        i32::from(b':'),
                        crate::input::prompt::prompt_hf::buffers(),
                    );
                    *h.command_row = *h.rows - 1;
                    *h.skip_redraw = true;
                    *h.wait_return = false;
                }
                if *h.confirm_used != 0 {
                    result = true;
                } else {
                    *h.interrupt = true;
                    *h.quit_more = true;
                }
                *h.lines_left = *h.rows - 1;
            } else if code == retired::PAGER_KEYS[6] {
                retired::multiqueue_process_events(*h.resize_events);
                redraw = true;
                scroll = 0;
            } else {
                more_message(true, h);
                continue;
            }
            debug_assert!(scroll == 0 || !redraw);
            if scroll != 0 || redraw {
                if scroll < 0 || redraw {
                    let mut chunk = if last.is_null() {
                        line_start(*h.scroll_last)
                    } else if !(*last).previous.is_null() {
                        line_start((*last).previous)
                    } else {
                        ptr::null_mut()
                    };
                    let mut i = 0;
                    while i < *h.rows - 2 && !chunk.is_null() && !(*chunk).previous.is_null() {
                        chunk = line_start((*chunk).previous);
                        i += 1;
                    }
                    if !chunk.is_null() && (!(*chunk).previous.is_null() || redraw) {
                        let mut i = 0;
                        while i > scroll {
                            if chunk.is_null() || (*chunk).previous.is_null() {
                                break;
                            }
                            chunk = line_start((*chunk).previous);
                            last = if last.is_null() {
                                line_start(*h.scroll_last)
                            } else {
                                line_start((*last).previous)
                            };
                            i -= 1;
                        }
                        if scroll == -1 && !redraw {
                            crate::grid::controller::abi::reovim_grid_grid_ins_lines(
                                (*h.grids).message_grid,
                                0,
                                1,
                                *h.rows,
                                0,
                                *h.columns,
                                h.grids,
                            );
                            pager_clear(0, 1, h);
                            display_scroll_line(0, chunk, h);
                        } else {
                            pager_clear(0, *h.rows, h);
                            let mut row = 0;
                            while !chunk.is_null() && row < *h.rows - 1 {
                                chunk = display_scroll_line(row, chunk, h);
                                *h.scrolled += 1;
                                row += 1;
                            }
                            redraw = false;
                        }
                        scroll = 0;
                    }
                } else {
                    if *h.command_row >= *h.rows && !*(*h.ui).extensions.add(4) {
                        scroll_up(true, false, h);
                        *h.scrolled += 1;
                    }
                    while scroll > 0 && !last.is_null() {
                        if throttle(h) && !(*(*h.grids).message_grid).throttled {
                            *h.scrolled_flushed -= 1;
                            *h.scroll_discount += 1;
                        }
                        scroll_up(true, false, h);
                        increment_scrolled(h);
                        pager_clear(*h.rows - 2, *h.rows - 1, h);
                        last = display_scroll_line(*h.rows - 2, last, h);
                        scroll -= 1;
                    }
                }
                if scroll <= 0 {
                    pager_clear(*h.rows - 1, *h.rows, h);
                    more_message(false, h);
                    continue;
                }
                *h.lines_left = scroll;
            }
            break;
        }
        pager_clear(*h.rows - 1, *h.rows, h);
        *h.redraw_command = true;
        *h.clear_command = false;
        *h.mode_displayed = false;
        *h.state = old_state;
        (*h.prompt_input).set_mouse();
        if *h.quit_more {
            *h.message_row = *h.rows - 1;
            *h.column = 0;
        }
        *h.pager_entered = false;
        result
    }
}
export!(reovim_do_more_prompt,(typed:i32)->bool,h,{more_prompt(typed,h)});
export!(reovim_msg_moremsg,(full:bool)->(),h,{more_message(full,h)});

unsafe fn start(h: &Host) {
    unsafe {
        let mut returned = false;
        *h.message_row = (*h.message_row).max(*h.command_row);
        if *h.silent == 0 {
            ((*h.allocation).free)((*h.kept).cast());
            *h.kept = ptr::null_mut();
            *h.file_info = false;
        }
        let groups = (*h.groups).groups;
        if *(*groups).need_changed {
            crate::highlight_group::reovim_highlight_changed(groups);
        }
        if *h.need_clear || (*h.command_height == 0 && *h.redrawing_command) {
            *h.need_clear = false;
            if *h.silent == 0 {
                clear_eos(h);
            }
        }
        if *h.command_height == 0 && !*(*h.ui).extensions.add(4) && *h.scrolled == 0 {
            validate_grid(h);
            scroll_up(false, true, h);
            *h.scrolled += 1;
            *h.command_row = *h.rows - 1;
        }
        if *h.scroll == 0 && *(*h.grids).full_screen {
            *h.message_row = *h.command_row;
            *h.column = 0;
        } else if (*h.did_out || *h.command_height == 0) && !*(*h.ui).extensions.add(4) {
            if *h.command_height == 0 && !*h.did_out && use_printf(h) {
                display(c"\n".as_ptr().cast(), 1, 0, false, h);
            } else {
                put_character(10, 0, h);
            }
            returned = true;
            *h.command_row = *h.message_row;
        }
        if !*h.did_any || *h.lines_left < 0 {
            *h.lines_left = *h.command_row;
            *h.did_any = false;
        }
        if *h.silent == 0 {
            *h.did_out = false;
        }
        if *(*h.ui).extensions.add(4) {
            flush_external(h);
        }
        if !returned {
            redirect(c"\n".as_ptr().cast(), 1, h);
        }
    }
}
unsafe fn end(h: &Host) -> bool {
    unsafe {
        if !*h.exiting && *h.wait_return && *h.state & h.command_mode == 0 {
            wait_return(0, h);
            return false;
        }
        flush_external(h);
        true
    }
}
unsafe fn delay(mut milliseconds: u64, ignore: bool, h: &Host) {
    unsafe {
        if *(*h.ui).extensions.add(4) {
            return;
        }
        if *h.testing {
            milliseconds = 100;
        }
        retired::reovim_message_delay_log(milliseconds);
        crate::ui::reovim_ui_flush(h.ui);
        retired::os_delay(milliseconds, ignore);
    }
}
export!(reovim_msg_start,()->(),h,{start(h)});
export!(reovim_msg_end,()->bool,h,{end(h)});
export!(reovim_msg_end_prompt,()->(),h,{*h.wait_return=false;*h.error_displayed=false;*h.command_row= *h.message_row;*h.column=0;if *h.silent==0 {clear_eos(h);}*h.lines_left= -1;});
export!(reovim_messaging,()->bool,h,{let b=crate::input::prompt::prompt_hf::buffers();!(*crate::input::reader::rh_hf::lazy_redraw()!=0 && crate::input::buffer::reovim_char_avail(b) && !*crate::input::buffer::buffer_hf::key_typed()) && (*h.command_height>0 || *(*h.ui).extensions.add(4))});
export!(reovim_msg_delay,(milliseconds:u64,ignore:bool)->(),h,{delay(milliseconds,ignore,h)});
export!(reovim_msg_check_for_delay,(scroll:bool)->(),h,{if (*h.error_displayed || (scroll && *h.scroll!=0)) && !*h.did_wait && *h.error_silent==0 && !*h.assert_fails && !*(*h.ui).extensions.add(4) {delay(1006,true,h);*h.error_displayed=false;if scroll {*h.scroll=0;}}});

unsafe fn screen_size(text: *const u8, h: &Host) -> i32 {
    unsafe {
        let o = &*h.options;
        let width = (o.unicode_width_options)();
        crate::text::reovim_text_screen_size(
            text,
            i32::MAX,
            &width,
            o.unicode_property,
            h.breaks,
            *h.arabic != 0 && *h.bidi == 0,
        )
    }
}
unsafe fn pointer_cells(text: *const u8, h: &Host) -> i32 {
    unsafe {
        if *text >= 128 {
            unicode_cells(text, h)
        } else {
            i32::from(*(*h.text).chartab.add(*text as usize) & 7)
        }
    }
}
unsafe fn truncate(text: *const u8, output: *mut u8, room_in: i32, capacity: i32, h: &Host) {
    unsafe {
        let mut room = room_in - 3;
        let mut length = 0;
        if *text == 0 {
            if capacity > 0 {
                *output = 0;
            }
            return;
        }
        if room_in < 3 {
            room = 0;
        }
        let mut half = room / 2;
        let mut end = 0;
        while length < half && end < capacity {
            if *text.add(end as usize) == 0 {
                *output.add(end as usize) = 0;
                return;
            }
            let cells = pointer_cells(text.add(end as usize), h);
            if length + cells > half {
                break;
            }
            length += cells;
            *output.add(end as usize) = *text.add(end as usize);
            let current = text.add(end as usize);
            let mut n = if (32..127).contains(&*current) && *current.add(1) < 128 {
                1
            } else {
                cluster(current, 0, false, h)
            };
            loop {
                n -= 1;
                if n <= 0 {
                    break;
                }
                end += 1;
                if end == capacity {
                    break;
                }
                *output.add(end as usize) = *text.add(end as usize);
            }
            end += 1;
        }
        half = crate::garray::string_len(text) as i32;
        let mut tail = half;
        loop {
            half =
                half - crate::value::mbyte::reovim_utf_head_off(
                    text,
                    text.offset((half - 1) as isize),
                    h.mbyte,
                ) - 1;
            let cells = pointer_cells(text.add(half as usize), h);
            if length + cells > room || half == 0 {
                break;
            }
            length += cells;
            tail = half;
        }
        if tail <= end + 3 {
            if text != output.cast_const() {
                length = crate::garray::string_len(text) as i32;
                if length >= capacity {
                    length = capacity - 1;
                }
                length = length - end + 1;
                if length < 1 {
                    *output.offset((end - 1) as isize) = 0;
                } else {
                    ptr::copy(
                        text.add(end as usize),
                        output.add(end as usize),
                        length as usize,
                    );
                }
            }
        } else if end + 3 < capacity {
            ptr::copy(c"...".as_ptr().cast::<u8>(), output.add(end as usize), 3);
            length = crate::garray::string_len(text.add(tail as usize)) as i32 + 1;
            if length >= capacity - end - 3 {
                length = capacity - end - 3 - 1;
            }
            ptr::copy(
                text.add(tail as usize),
                output.add((end + 3) as usize),
                length as usize,
            );
            *output.offset((end + 3 + length - 1) as isize) = 0;
        } else {
            *output.offset((capacity - 1) as isize) = 0;
        }
    }
}
unsafe fn string_truncate(text: *const u8, force: bool, h: &Host) -> *mut u8 {
    unsafe {
        if (*h.scroll == 0
            && !*h.wait_return
            && crate::options::reovim_shortmess(retired::TRUNCATE_FLAGS[0], h.options)
            && !*h.exmode
            && *h.silent == 0
            && !*(*h.ui).extensions.add(4))
            || force
        {
            let mut len = screen_size(text, h);
            let room = if *h.scrolled != 0 {
                (*h.rows - *h.message_row) * *h.columns - 1
            } else {
                (*h.rows - *h.message_row - 1) * *h.columns + *h.ruler_column - 1
            };
            if len > room && room > 0 {
                len = (room + 2) * 18;
                let buffer = ((*h.allocation).malloc)(len as usize).cast::<u8>();
                truncate(text, buffer, room, len, h);
                return buffer;
            }
        }
        ptr::null_mut()
    }
}
unsafe fn may_truncate(force: bool, mut text: *mut u8, h: &Host) -> *mut u8 {
    unsafe {
        if *(*h.ui).extensions.add(4) {
            return text;
        }
        let room = (*h.rows - *h.command_row - 1) * *h.columns + *h.ruler_column - 1;
        if room > 0
            && (force
                || (crate::options::reovim_shortmess(retired::TRUNCATE_FLAGS[1], h.options)
                    && !*h.exmode))
            && crate::garray::string_len(text) as i32 - room > 0
        {
            let mut size = screen_size(text, h);
            if size <= room {
                return text;
            }
            let mut n = 0;
            while size >= room {
                size -= unicode_cells(text.add(n), h);
                n += cluster(text.add(n), 0, false, h) as usize;
            }
            n -= 1;
            text = text.add(n);
            *text = b'<';
        }
        text
    }
}
unsafe fn multiline(
    text: ApiString,
    highlight: i32,
    interrupt: bool,
    history: bool,
    clear: *mut bool,
    h: &Host,
) {
    unsafe {
        let mut cursor = text.data.cast_const();
        let mut chunk = cursor;
        while cursor.offset_from(text.data) < text.size as isize {
            if interrupt && *h.interrupt {
                return;
            }
            if matches!(*cursor, b'\n' | b'\t' | b'\r' | 7) {
                outtrans_len(
                    chunk,
                    cursor.offset_from(chunk) as i32,
                    highlight,
                    history,
                    h,
                );
                if *cursor != b'\t' && *clear {
                    if *h.silent == 0 {
                        clear_eos(h);
                    }
                    *clear = false;
                }
                if *cursor == 7 {
                    crate::ui::reovim_vim_beep(h.shell_bell, h.ui);
                } else {
                    put_character(i32::from(*cursor), highlight, h);
                }
                chunk = cursor.add(1);
            }
            cursor = cursor.add(1);
        }
        if *chunk != 0 || chunk == text.data {
            outtrans_len(
                chunk,
                (text.size as isize - chunk.offset_from(text.data)) as i32,
                highlight,
                history,
                h,
            );
        }
    }
}
unsafe fn message(
    mut text: *const u8,
    highlight: i32,
    keep: bool,
    multiple: bool,
    h: &Host,
) -> bool {
    unsafe {
        if keep && multiple {
            std::process::abort();
        }
        if !*h.error_displayed && filtered(text, h) {
            return true;
        }
        if highlight == 0 {
            crate::value::expression::evaluator::reovim_set_vim_var_string(
                h.evaluator,
                retired::VV_STATUSMSG,
                text,
                -1,
            );
        }
        if *h.message_entered >= 3 {
            return true;
        }
        *h.message_entered += 1;
        if *h.multihl == 0 {
            let changed = text != (*h.kept).cast_const()
                || (*text != b'<'
                    && !(*h.last).is_null()
                    && core::ffi::CStr::from_ptr(text.cast())
                        != core::ffi::CStr::from_ptr(
                            (*(*(*h.last)).message.items).text.data.cast(),
                        ));
            if changed {
                add_history(text, -1, highlight, h);
            }
        }
        if *h.multihl == 0 {
            start(h);
        }
        let buffer = string_truncate(text, false, h);
        if !buffer.is_null() {
            text = buffer;
        }
        let mut clear = true;
        if multiple {
            multiline(
                ApiString {
                    data: text.cast_mut(),
                    size: crate::garray::string_len(text),
                },
                highlight,
                false,
                false,
                &mut clear,
                h,
            );
        } else {
            outtrans_len(
                text,
                crate::garray::string_len(text) as i32,
                highlight,
                false,
                h,
            );
        }
        if clear && *h.silent == 0 {
            clear_eos(h);
        }
        let result = if *h.multihl == 0 { end(h) } else { true };
        if keep
            && result
            && screen_size(text, h) < (*h.rows - *h.command_row - 1) * *h.columns + *h.ruler_column
        {
            keep_message(text, 0, h);
        }
        *h.file_info = false;
        ((*h.allocation).free)(buffer.cast());
        *h.message_entered -= 1;
        result
    }
}
export!(reovim_trunc_string,(text:*const u8,output:*mut u8,room:i32,capacity:i32)->(),h,{truncate(text,output,room,capacity,h)});
export!(reovim_msg_strtrunc,(text:*const u8,force:i32)->*mut u8,h,{string_truncate(text,force!=0,h)});
export!(reovim_msg_may_trunc,(force:bool,text:*mut u8)->*mut u8,h,{may_truncate(force,text,h)});
export!(reovim_msg_multiline,(text:ApiString,highlight:i32,interrupt:bool,history:bool,clear:*mut bool)->(),h,{multiline(text,highlight,interrupt,history,clear,h)});
export!(reovim_msg_keep,(text:*const u8,highlight:i32,keep:bool,multiple:bool)->bool,h,{message(text,highlight,keep,multiple,h)});
export!(reovim_msg,(text:*const u8,highlight:i32)->bool,h,{message(text,highlight,false,false,h)});
export!(reovim_verb_msg,(text:*const u8)->i32,h,{verbose_enter(h);let result=message(text,0,false,false,h);verbose_leave(h);i32::from(result)});
export!(reovim_msg_trunc,(text:*mut u8,force:bool,highlight:i32)->*mut u8,h,{add_history(text,-1,highlight,h);let text=may_truncate(force,text,h);*h.history_off=true;let ok=message(text,highlight,false,false,h);*h.history_off=false;if ok{text}else{ptr::null_mut()}});

unsafe fn reset_source(h: &Host) {
    unsafe {
        ((*h.allocation).free)((*h.last_source).cast());
        *h.last_source = ptr::null_mut();
        *h.last_source_line = 0;
    }
}
unsafe fn hit_return(newline: bool, h: &Host) {
    unsafe {
        let saved = *h.more;
        if !newline {
            *h.more = 0;
        }
        if *h.did_out {
            put_character(10, 0, h);
        }
        *h.more = 0;
        if *h.interrupt {
            puts(
                (crate::input::prompt::prompt_hf::translate)(c"Interrupt: ".as_ptr().cast()),
                0,
                false,
                h,
            );
        }
        puts(
            (crate::input::prompt::prompt_hf::translate)(
                c"Press ENTER or type command to continue".as_ptr().cast(),
            ),
            retired::HLF_R,
            false,
            h,
        );
        if !use_printf(h) && *h.silent == 0 {
            clear_eos(h);
        }
        *h.more = saved;
    }
}
unsafe fn wait_return(redraw: i32, h: &Host) {
    unsafe {
        if redraw == 1 {
            crate::screen::reovim_redraw_all_later(retired::REDRAW_KINDS[1], h.screen);
        }
        if *(*h.ui).extensions.add(4) {
            crate::input::prompt::reovim_prompt_for_input(
                c"Press any key to continue".as_ptr().cast_mut().cast(),
                retired::HLF_M,
                true,
                ptr::null_mut(),
                h.prompt_input,
            );
            return;
        }
        if *h.silent != 0 || (*h.headless && *(*h.ui).count == 0) {
            return;
        }
        let b = crate::input::prompt::prompt_hf::buffers();
        if *crate::input::reader::mr_hf::busy() > 0 {
            return;
        }
        *h.wait_return = true;
        if *crate::input::prompt::prompt_hf::no_wait() != 0 {
            if !*h.exmode {
                *h.command_row = *h.message_row;
            }
            return;
        }
        *h.redirect_off = true;
        let old_state = *h.state;
        let mut code;
        if *h.quit_more {
            code = 13;
            *h.quit_more = false;
            *h.interrupt = false;
        } else if *h.exmode {
            puts(c" ".as_ptr().cast(), 0, false, h);
            code = 13;
            *h.interrupt = false;
        } else if !crate::input::buffer::reovim_stuff_empty(b) {
            code = 13;
        } else {
            *h.state = retired::MODE_HITRETURN;
            (*h.prompt_input).set_mouse();
            *h.command_row = *h.message_row;
            if *h.need_timestamps {
                (h.check_timestamps)(0);
            }
            if *h.command_height == 0 && !*(*h.ui).extensions.add(4) && *h.scrolled == 0 {
                validate_grid(h);
                scroll_up(false, true, h);
                *h.scrolled += 1;
                *h.command_row = *h.rows - 1;
            }
            if *h.message_flags & retired::K_OPT_MOPT_FLAG_HIT_ENTER != 0 {
                hit_return(true, h);
                loop {
                    let interrupted = *h.interrupt;
                    *crate::input::buffer::buffer_hf::no_mapping() += 1;
                    *crate::input::buffer::buffer_hf::allow_keys() += 1;
                    let saved_recording = *crate::input::register::reg_hf::recording();
                    let saved_output = *crate::input::buffer::buffer_hf::script_output();
                    *crate::input::register::reg_hf::recording() = 0;
                    *crate::input::buffer::buffer_hf::script_output().cast_mut() = ptr::null_mut();
                    code = crate::input::buffer::reovim_safe_vgetc(b);
                    if interrupted && *h.global_busy == 0 {
                        *h.interrupt = false;
                    }
                    *crate::input::buffer::buffer_hf::no_mapping() -= 1;
                    *crate::input::buffer::buffer_hf::allow_keys() -= 1;
                    *crate::input::register::reg_hf::recording() = saved_recording;
                    *crate::input::buffer::buffer_hf::script_output().cast_mut() = saved_output;
                    if *h.more != 0 {
                        if matches!(code, 98 | 2 | 107 | 117 | 103)
                            || code == retired::PAGER_KEYS[1]
                            || code == retired::PAGER_KEYS[3]
                        {
                            if *h.scrolled > *h.rows {
                                more_prompt(code, h);
                            } else {
                                *h.did_out = false;
                                code = h.ignored_keys[0];
                                *h.column = 0;
                            }
                            if *h.quit_more {
                                code = 13;
                                *h.quit_more = false;
                                *h.interrupt = false;
                            } else if code != h.ignored_keys[0] {
                                code = h.ignored_keys[0];
                                hit_return(false, h);
                            }
                        } else if *h.scrolled > *h.rows - 2
                            && (matches!(code, 106 | 100 | 102 | 6)
                                || code == retired::PAGER_KEYS[2]
                                || code == retired::PAGER_KEYS[4])
                        {
                            code = h.ignored_keys[0];
                        }
                    }
                    if !((interrupted && code == 3) || h.ignored_keys.contains(&code)) {
                        break;
                    }
                }
                crate::input::os::reovim_os_breakcheck(crate::input::prompt::prompt_hf::os());
                if retired::CLICK_KEYS.contains(&code) {
                    h.mouse_position();
                } else if !matches!(code, 13 | 10 | 32 | 3 | 113) {
                    crate::input::buffer::reovim_ins_char_typebuf(
                        *crate::input::buffer::buffer_hf::original_character(),
                        *crate::input::buffer::buffer_hf::original_modifiers(),
                        true,
                        b,
                    );
                    *h.do_redraw = true;
                }
            } else {
                code = 13;
                crate::command::lifecycle::reovim_cmd_sleep(
                    i64::from(*h.message_wait),
                    true,
                    h.sleep_host,
                );
            }
        }
        *h.redirect_off = false;
        if matches!(code, 58 | 63 | 47) {
            if !*h.exmode {
                *h.command_row = *h.message_row;
            }
            *h.skip_redraw = true;
            *h.do_redraw = false;
        }
        let temporary_state = *h.state;
        *h.state = old_state;
        (*h.prompt_input).set_mouse();
        check(h);
        *h.wait_return = false;
        *h.did_wait = true;
        *h.error_displayed = false;
        *h.lines_left = -1;
        reset_source(h);
        if !(*h.kept).is_null()
            && screen_size(*h.kept, h)
                >= (*h.rows - *h.command_row - 1) * *h.columns + *h.ruler_column
        {
            ((*h.allocation).free)((*h.kept).cast());
            *h.kept = ptr::null_mut();
        }
        if temporary_state == retired::MODE_SETWSIZE {
            crate::ui::reovim_ui_refresh(h.ui);
        } else if !*h.skip_redraw && (redraw == 1 || (*h.scrolled != 0 && redraw != -1)) {
            crate::screen::reovim_redraw_later(
                *(*(*h.grids).windows).current_win,
                retired::REDRAW_KINDS[0],
                h.screen,
            );
        }
    }
}
export!(reovim_reset_last_sourcing,()->(),h,{reset_source(h)});
export!(reovim_hit_return_msg,(newline:bool)->(),h,{hit_return(newline,h)});
export!(reovim_wait_return,(redraw:i32)->(),h,{wait_return(redraw,h)});

unsafe fn source_frame(h: &Host) -> *const SourceFrame {
    unsafe {
        let stack = &*h.source_stack;
        stack
            .data
            .cast::<SourceFrame>()
            .add((stack.len - 1) as usize)
    }
}
unsafe fn other_source(h: &Host) -> bool {
    unsafe {
        let stack = &*h.source_stack;
        if !stack.data.is_null() && stack.len > 0 {
            let name = (*source_frame(h)).name;
            if !name.is_null() {
                return (*h.last_source).is_null()
                    || core::ffi::CStr::from_ptr(name.cast())
                        != core::ffi::CStr::from_ptr((*h.last_source).cast());
            }
        }
        false
    }
}
unsafe fn error_source(h: &Host) -> *mut u8 {
    unsafe {
        let stack = &*h.source_stack;
        if !stack.data.is_null()
            && stack.len > 0
            && !(*source_frame(h)).name.is_null()
            && other_source(h)
        {
            let owned = retired::estack_sfile(0);
            let name = if owned.is_null() {
                (*source_frame(h)).name
            } else {
                owned
            };
            let format =
                (crate::input::prompt::prompt_hf::translate)(c"Error in %s:".as_ptr().cast());
            let capacity = crate::garray::string_len(name) + crate::garray::string_len(format) + 1;
            let buffer = ((*h.allocation).malloc)(capacity).cast::<u8>();
            snprintf(buffer, capacity, format, name);
            ((*h.allocation).free)(owned.cast());
            return buffer;
        }
        ptr::null_mut()
    }
}
unsafe fn error_line(h: &Host) -> *mut u8 {
    unsafe {
        if !(*source_frame(h)).name.is_null()
            && (other_source(h) || (*source_frame(h)).line != *h.last_source_line)
            && (*source_frame(h)).line != 0
        {
            let format = (crate::input::prompt::prompt_hf::translate)(c"line %4d:".as_ptr().cast());
            let capacity = 20 + crate::garray::string_len(format);
            let buffer = ((*h.allocation).malloc)(capacity).cast::<u8>();
            snprintf(buffer, capacity, format, (*source_frame(h)).line);
            return buffer;
        }
        ptr::null_mut()
    }
}
unsafe fn source(highlight: i32, h: &Host) {
    unsafe {
        if *h.source_recursive {
            return;
        }
        *h.source_recursive = true;
        *crate::input::prompt::prompt_hf::no_wait() += 1;
        let text = error_source(h);
        if !text.is_null() {
            *h.scroll = 1;
            message(text, highlight, false, false, h);
            ((*h.allocation).free)(text.cast());
        }
        let text = error_line(h);
        if !text.is_null() {
            message(text, retired::HLF_N, false, false, h);
            ((*h.allocation).free)(text.cast());
            *h.last_source_line = (*source_frame(h)).line;
        }
        if (*source_frame(h)).name.is_null() || other_source(h) {
            ((*h.allocation).free)((*h.last_source).cast());
            *h.last_source = ptr::null_mut();
            let name = (*source_frame(h)).name;
            if !name.is_null() {
                *h.last_source = crate::allocation::reovim_xstrdup(name, h.allocation);
                if !redirecting(h) {
                    put_character(10, highlight, h);
                }
            }
        }
        *crate::input::prompt::prompt_hf::no_wait() -= 1;
        *h.source_recursive = false;
    }
}
export!(reovim_other_sourcing_name,()->bool,h,{other_source(h)});
export!(reovim_get_emsg_source,()->*mut u8,h,{error_source(h)});
export!(reovim_get_emsg_lnum,()->*mut u8,h,{error_line(h)});
export!(reovim_msg_source,(highlight:i32)->(),h,{source(highlight,h)});

unsafe fn error_not_now(h: &Host) -> bool {
    unsafe {
        let debug = *h.debug_option;
        (*h.error_off > 0
            && crate::text_unicode::entry_vim_strchr(debug, 109).is_null()
            && crate::text_unicode::entry_vim_strchr(debug, 116).is_null())
            || *h.error_skip > 0
    }
}
unsafe fn error(
    text: *const u8,
    kind: *const u8,
    highlight: i32,
    multiple: bool,
    h: &Host,
) -> bool {
    unsafe {
        if error_not_now(h) {
            return true;
        }
        *h.called_error += 1;
        let severe = *h.severe_error;
        *h.severe_error = false;
        if *h.error_off == 0
            || !crate::text_unicode::entry_vim_strchr(*h.debug_option, 116).is_null()
        {
            let mut ignore = false;
            if crate::ex_eval::pending::reovim_cause_errthrow(
                text,
                multiple,
                *h.multihl > 1,
                severe,
                &mut ignore,
                h.pending,
            ) {
                if !ignore {
                    *h.did_error += 1;
                }
                return true;
            }
            if *h.assert_fails && (*h.assert_message).is_null() {
                *h.assert_message = crate::allocation::reovim_xstrdup(text, h.allocation);
                *h.assert_line = i64::from((*source_frame(h)).line);
                ((*h.allocation).free)((*h.assert_context).cast());
                let name = (*source_frame(h)).name;
                *h.assert_context = crate::allocation::reovim_xstrdup(
                    if name.is_null() {
                        c"".as_ptr().cast()
                    } else {
                        name
                    },
                    h.allocation,
                );
            }
            crate::value::expression::evaluator::reovim_set_vim_var_string(
                h.evaluator,
                retired::VV_ERRMSG,
                text,
                -1,
            );
            if *h.error_silent != 0 {
                if !*h.error_no_redirect {
                    start(h);
                    let p = error_source(h);
                    if !p.is_null() {
                        let len = crate::garray::string_len(p);
                        *p.add(len) = 10;
                        redirect(p, (len + 1) as isize, h);
                        ((*h.allocation).free)(p.cast());
                    }
                    let p = error_line(h);
                    if !p.is_null() {
                        let len = crate::garray::string_len(p);
                        *p.add(len) = 10;
                        redirect(p, (len + 1) as isize, h);
                        ((*h.allocation).free)(p.cast());
                    }
                    redirect(text, crate::garray::string_len(text) as isize, h);
                }
                retired::reovim_message_error_log(
                    true,
                    text,
                    (*source_frame(h)).name,
                    (*source_frame(h)).line,
                );
                return true;
            }
            retired::reovim_message_error_log(
                false,
                text,
                (*source_frame(h)).name,
                (*source_frame(h)).line,
            );
            *h.exit_value = 1;
            *h.silent = 0;
            *h.command_silent = false;
            if *h.global_busy != 0 {
                *h.global_busy += 1;
            }
            let b = crate::input::prompt::prompt_hf::buffers();
            if *h.error_bell != 0 {
                crate::input::reader::reovim_beep_flush(crate::input::reader::rh_hf::mapping());
            } else {
                crate::input::buffer::reovim_flush_buffers(retired::FLUSH_MINIMAL, b);
            }
            *h.did_error += 1;
        }
        *h.error_displayed = true;
        if *h.scrolled != 0 {
            *h.wait_return = true;
        }
        set_kind(kind, h);
        *h.scroll = 1;
        let saved = *h.skip_flush;
        *h.skip_flush = true;
        source(highlight, h);
        *h.nowait = false;
        let result = message(text, highlight, false, multiple, h);
        *h.skip_flush = saved;
        result
    }
}
unsafe fn internal_message(text: *const u8, h: &Host) {
    unsafe {
        if error_not_now(h) {
            return;
        }
        error(text, c"emsg".as_ptr().cast(), h.error_highlight, false, h);
        if retired::ABORT_INTERNAL {
            crate::value::expression::evaluator::reovim_set_vim_var_string(
                h.evaluator,
                retired::VV_ERRMSG,
                text,
                -1,
            );
            put_character(10, 0, h);
            crate::ui::reovim_ui_flush(h.ui);
            std::process::abort();
        }
    }
}
export!(reovim_emsg_not_now,()->i32,h,{i32::from(error_not_now(h))});
export!(reovim_emsg_multiline,(text:*const u8,kind:*const u8,highlight:i32,multiple:bool)->bool,h,{error(text,kind,highlight,multiple,h)});
export!(reovim_emsg,(text:*const u8)->bool,h,{error(text,c"emsg".as_ptr().cast(),h.error_highlight,false,h)});
export!(reovim_iemsg,(text:*const u8)->(),h,{internal_message(text,h)});
export!(reovim_msg_semsg_event,(args:*mut *mut c_void)->(),h,{let text=(*args).cast::<u8>();error(text,c"emsg".as_ptr().cast(),h.error_highlight,false,h);((*h.allocation).free)(text.cast());});
export!(reovim_msg_semsg_multiline_event,(args:*mut *mut c_void)->(),h,{let text=(*args).cast::<u8>();error(text,c"emsg".as_ptr().cast(),h.error_highlight,true,h);((*h.allocation).free)(text.cast());});

unsafe fn filtered(text: *const u8, h: &Host) -> bool {
    unsafe {
        if (*h.filter_match).prog.is_null() {
            return false;
        }
        let matched = crate::regex::reovim_vim_regexec_string(
            h.filter_match,
            text,
            0,
            false,
            (*h.grids).regex,
        );
        if *h.filter_force { matched } else { !matched }
    }
}
unsafe fn increment_scrolled(h: &Host) {
    unsafe {
        if *crate::value::expression::evaluator::vars::reovim_vars_get_string(
            retired::VV_SCROLLSTART,
            h.vars,
        ) == 0
        {
            let mut text = (*source_frame(h)).name;
            let mut owned = ptr::null_mut::<u8>();
            let length;
            if text.is_null() {
                text = (crate::input::prompt::prompt_hf::translate)(c"Unknown".as_ptr().cast())
                    .cast_mut();
                length = crate::garray::string_len(text);
            } else {
                let capacity = crate::garray::string_len(text) + 40;
                owned = ((*h.allocation).malloc)(capacity).cast();
                let format =
                    (crate::input::prompt::prompt_hf::translate)(c"%s line %lld".as_ptr().cast());
                let mut args = [
                    crate::value::Value {
                        kind: 2,
                        lock: 0,
                        data: crate::value::Payload { string: text },
                    },
                    crate::value::Value {
                        kind: 1,
                        lock: 0,
                        data: crate::value::Payload {
                            number: i64::from((*source_frame(h)).line),
                        },
                    },
                    crate::value::Value {
                        kind: 0,
                        lock: 0,
                        data: crate::value::Payload { number: 0 },
                    },
                ];
                let written = crate::format::output::reovim_vsnprintf_typval(
                    owned,
                    capacity,
                    format,
                    ptr::null_mut(),
                    args.as_mut_ptr(),
                    h.formatter,
                );
                length = if written < 0 {
                    *owned = 0;
                    0
                } else {
                    (written as usize).min(capacity - 1)
                };
                text = owned;
            }
            crate::value::expression::evaluator::reovim_set_vim_var_string(
                h.evaluator,
                retired::VV_SCROLLSTART,
                text,
                length as isize,
            );
            ((*h.allocation).free)(owned.cast());
        }
        *h.scrolled += 1;
        crate::screen::reovim_set_must_redraw(retired::REDRAW_KINDS[0], h.screen);
    }
}
export!(reovim_message_filtered,(text:*const u8)->bool,h,{filtered(text,h)});
export!(reovim_inc_msg_scrolled,()->(),h,{increment_scrolled(h)});

unsafe fn copied_string(text: ApiString, h: &Host) -> ApiString {
    unsafe {
        if text.data.is_null() {
            return ApiString {
                data: ptr::null_mut(),
                size: 0,
            };
        }
        let data = ((*h.allocation).malloc)(text.size + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text.data, data, text.size);
        *data.add(text.size) = 0;
        ApiString {
            data,
            size: text.size,
        }
    }
}
unsafe fn highlighted_push(message: *mut Highlighted, chunk: Chunk, h: &Host) {
    unsafe {
        if (*message).size == (*message).capacity {
            (*message).capacity = if (*message).capacity == 0 {
                8
            } else {
                (*message).capacity * 2
            };
            (*message).items = ((*h.allocation).realloc)(
                (*message).items.cast(),
                (*message).capacity * core::mem::size_of::<Chunk>(),
            )
            .cast();
        }
        (*message).items.add((*message).size).write(chunk);
        (*message).size += 1;
    }
}
unsafe fn equals(text: *const u8, wanted: &core::ffi::CStr) -> bool {
    unsafe { !text.is_null() && core::ffi::CStr::from_ptr(text.cast()) == wanted }
}
unsafe fn progress_format(message: Highlighted, data: *mut MessageData, h: &Host) -> Highlighted {
    unsafe {
        let mut updated = Highlighted {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        if (*data).title.size != 0 {
            let status = (*data).status.data;
            let name = if equals(status, c"success") {
                Some(c"OkMsg")
            } else if equals(status, c"failed") {
                Some(c"ErrorMsg")
            } else if equals(status, c"running") {
                Some(c"MoreMsg")
            } else if equals(status, c"cancel") {
                Some(c"WarningMsg")
            } else {
                None
            };
            let highlight = name.map_or(0, |name| {
                crate::highlight_group::reovim_syn_check_group(
                    name.as_ptr().cast(),
                    name.to_bytes().len(),
                    (*h.groups).groups,
                )
            });
            highlighted_push(
                &mut updated,
                Chunk {
                    text: copied_string((*data).title, h),
                    highlight,
                },
                h,
            );
            highlighted_push(
                &mut updated,
                Chunk {
                    text: copied_string(api_string(c": ".as_ptr().cast()), h),
                    highlight: 0,
                },
                h,
            );
        }
        if (*data).percent > 0 {
            let mut buffer = [0u8; 10];
            snprintf(
                buffer.as_mut_ptr(),
                buffer.len(),
                c"%3ld%% ".as_ptr().cast(),
                (*data).percent,
            );
            let text = copied_string(api_string(buffer.as_ptr()), h);
            let highlight = crate::highlight_group::reovim_syn_check_group(
                c"WarningMsg".as_ptr().cast(),
                10,
                (*h.groups).groups,
            );
            highlighted_push(&mut updated, Chunk { text, highlight }, h);
        }
        if updated.size != 0 {
            for i in 0..message.size {
                let chunk = *message.items.add(i);
                highlighted_push(
                    &mut updated,
                    Chunk {
                        text: copied_string(chunk.text, h),
                        highlight: chunk.highlight,
                    },
                    h,
                );
            }
            updated
        } else {
            message
        }
    }
}
#[allow(clippy::too_many_arguments)] // Preserve the connected Native message contract.
unsafe fn multihl(
    mut id: crate::decoration::ApiObject,
    mut chunks: Highlighted,
    kind: *const u8,
    history: bool,
    err: bool,
    data: *mut MessageData,
    clear: *mut bool,
    h: &Host,
) -> crate::decoration::ApiObject {
    unsafe {
        if id.kind == 0 {
            id = integer(*h.next_id);
            *h.next_id += 1;
        } else if id.kind == 2 && !(id.data.integer > 0 && id.data.integer < *h.next_id) {
            std::process::abort();
        }
        let progress = equals(kind, c"progress");
        if progress && *h.progress_target & 1 == 0 {
            *clear = true;
            return id;
        }
        *crate::input::prompt::prompt_hf::no_wait() += 1;
        start(h);
        if *h.silent == 0 {
            clear_eos(h);
        }
        let mut need_clear = false;
        let mut updated = false;
        if !kind.is_null() {
            set_kind(kind, h);
        }
        *h.skip_flush = true;
        *h.message_id = id;
        if progress && !data.is_null() {
            let formatted = progress_format(chunks, data, h);
            if formatted.items != chunks.items {
                *clear = true;
                updated = true;
                chunks = formatted;
            }
        }
        for i in 0..chunks.size {
            let chunk = *chunks.items.add(i);
            *h.multihl += 1;
            if err {
                error(chunk.text.data, kind, chunk.highlight, true, h);
            } else {
                multiline(chunk.text, chunk.highlight, true, false, &mut need_clear, h);
            }
            debug_assert!(!*(*h.ui).extensions.add(4) || kind.is_null() || *h.kind == kind);
        }
        if history && chunks.size != 0 {
            add_highlighted(chunks, false, h);
        }
        *h.skip_flush = false;
        *h.multihl = 0;
        *crate::input::prompt::prompt_hf::no_wait() -= 1;
        end(h);
        if updated && !(history && chunks.size != 0) {
            free_highlighted(chunks, h);
        }
        id
    }
}
unsafe fn prefix(text: *const u8, wanted: &[u8]) -> bool {
    unsafe {
        for (i, byte) in wanted.iter().enumerate() {
            if *text.add(i) != *byte {
                return false;
            }
        }
        true
    }
}
unsafe fn parse_nonneg_i32(cursor: &mut *mut u8) -> i32 {
    unsafe {
        let mut p = *cursor;
        let mut val: i32 = 0;
        let mut overflow = false;
        while (*p).is_ascii_digit() {
            let d = i32::from(*p - b'0');
            if let Some(next) = val.checked_mul(10).and_then(|v| v.checked_add(d)) {
                val = next;
            } else {
                overflow = true;
            }
            p = p.add(1);
        }
        *cursor = p;
        if overflow { i32::MAX } else { val }
    }
}
unsafe fn policy(h: &Host) -> i32 {
    unsafe {
        let mut flags = 0;
        let mut wait = 0;
        let mut history = 0;
        let mut target = 0;
        let mut text = *h.messages_option;
        while *text != 0 {
            if prefix(text, b"hit-enter") {
                text = text.add(9);
                flags |= retired::POLICY_FLAGS[0];
            } else if prefix(text, b"wait:") && (*text.add(5)).is_ascii_digit() {
                text = text.add(5);
                wait = parse_nonneg_i32(&mut text);
                flags |= retired::POLICY_FLAGS[1];
            } else if prefix(text, b"history:") && (*text.add(8)).is_ascii_digit() {
                text = text.add(8);
                history = parse_nonneg_i32(&mut text);
                flags |= retired::POLICY_FLAGS[2];
            } else if prefix(text, b"progress:") {
                text = text.add(9);
                flags |= retired::POLICY_FLAGS[3];
                if *text == b'c' {
                    target |= 1;
                    text = text.add(1);
                }
            }
            if !matches!(*text, 0 | b',') {
                return 0;
            }
            if *text == b',' {
                text = text.add(1);
            }
        }
        if flags & (retired::POLICY_FLAGS[0] | retired::POLICY_FLAGS[1]) == 0
            || flags & retired::POLICY_FLAGS[2] == 0
        {
            return 0;
        }
        debug_assert!(history >= 0);
        if history > 10000 {
            return 0;
        }
        debug_assert!(wait >= 0);
        if wait > 10000 {
            return 0;
        }
        *h.message_flags = flags;
        *h.message_wait = wait;
        *h.progress_target = target;
        *h.maximum = history;
        clear_history(history, h);
        1
    }
}
unsafe fn string_object(text: ApiString) -> crate::decoration::ApiObject {
    crate::decoration::ApiObject {
        kind: 4,
        data: crate::decoration::ApiData { string: text },
    }
}
unsafe fn array_object(array: crate::decoration::ApiArray) -> crate::decoration::ApiObject {
    crate::decoration::ApiObject {
        kind: 5,
        data: crate::decoration::ApiData { array },
    }
}
unsafe fn history_command(
    command: *mut crate::value::expression::evaluator::userfunc::ExCommand,
    h: &Host,
) {
    unsafe {
        if equals((*command).arg, c"clear") {
            clear_history(
                if (*command).address_count != 0 {
                    (*command).lastline
                } else {
                    0
                },
                h,
            );
            return;
        }
        if *(*command).arg != 0 {
            error(
                (crate::input::prompt::prompt_hf::translate)(h.invalid_argument),
                c"emsg".as_ptr().cast(),
                h.error_highlight,
                false,
                h,
            );
            return;
        }
        let mut entries = empty_array();
        let mut item = if (*command).skip != 0 {
            *h.temporary
        } else {
            *h.first
        };
        let mut skip = if (*command).address_count != 0 {
            *h.length - (*command).lastline
        } else {
            0
        };
        while !item.is_null() {
            if (*item).temporary && (*command).skip == 0 {
                item = (*item).next;
                continue;
            }
            let before = skip;
            skip -= 1;
            if before > 0 {
                item = (*item).next;
                continue;
            }
            if *(*h.ui).extensions.add(4) && *h.silent == 0 {
                let mut entry = empty_array();
                array_push(
                    &mut entry,
                    string_object(copied_string(api_string((*item).kind), h)),
                    h,
                );
                let mut content = empty_array();
                for i in 0..(*item).message.size {
                    let chunk = *(*item).message.items.add(i);
                    let mut part = empty_array();
                    let attr = if chunk.highlight != 0 {
                        crate::highlight_group::boundary::reovim_group_syn_id2attr(
                            chunk.highlight,
                            h.groups,
                        )
                    } else {
                        0
                    };
                    array_push(&mut part, integer(i64::from(attr)), h);
                    array_push(&mut part, string_object(copied_string(chunk.text, h)), h);
                    array_push(&mut part, integer(i64::from(chunk.highlight)), h);
                    array_push(&mut content, array_object(part), h);
                }
                array_push(&mut entry, array_object(content), h);
                array_push(
                    &mut entry,
                    crate::decoration::ApiObject {
                        kind: 1,
                        data: crate::decoration::ApiData {
                            boolean: (*item).append,
                        },
                    },
                    h,
                );
                array_push(&mut entries, array_object(entry), h);
            }
            if redirecting(h) || !*(*h.ui).extensions.add(4) {
                *h.silent += i32::from(*(*h.ui).extensions.add(4));
                let mut clear = false;
                multihl(
                    crate::decoration::ApiObject {
                        kind: 0,
                        data: crate::decoration::ApiData { integer: 0 },
                    },
                    (*item).message,
                    (*item).kind,
                    false,
                    false,
                    ptr::null_mut(),
                    &mut clear,
                    h,
                );
                *h.silent -= i32::from(*(*h.ui).extensions.add(4));
            }
            item = (*item).next;
        }
        if entries.size > 0 {
            retired::ui_call_msg_history_show(entries, (*command).skip != 0);
            retired::reovim_api_direct_api_free_array(entries);
        }
    }
}
export!(reovim_format_progress_message,(message:Highlighted,data:*mut MessageData)->Highlighted,h,{progress_format(message,data,h)});
export!(reovim_msg_multihl,(id:crate::decoration::ApiObject,chunks:Highlighted,kind:*const u8,history:bool,err:bool,data:*mut MessageData,clear:*mut bool)->crate::decoration::ApiObject,h,{multihl(id,chunks,kind,history,err,data,clear,h)});
export!(reovim_messagesopt_changed,()->i32,h,{policy(h)});
export!(reovim_ex_messages,(command:*mut crate::value::expression::evaluator::userfunc::ExCommand)->(),h,{history_command(command,h)});
export!(reovim_msg_make,(text:*const u8)->(),h,{let mut text=crate::text::reovim_text_skipwhite(text);let mut i=5;while *text!=0 && i>=0 {let code= *text;text=text.add(1);if code!=b"eeffoc"[i as usize] {break;}i-=1;}if i<0 {put_character(10,0,h);for byte in b"Plon#dqg#vxjduB" {put_character(i32::from(*byte)-3,0,h);}}});

unsafe fn warning(text: *const u8, highlight: bool, history: bool, h: &Host) {
    unsafe {
        if *h.silent != 0 {
            return;
        }
        let saved = *h.history_off;
        *h.history_off = !history;
        *crate::input::prompt::prompt_hf::no_wait() += 1;
        crate::value::expression::evaluator::reovim_set_vim_var_string(
            h.evaluator,
            h.warning_index,
            text,
            -1,
        );
        ((*h.allocation).free)((*h.kept).cast());
        *h.kept = ptr::null_mut();
        *h.kept_highlight = if highlight { h.warning_highlight } else { 0 };
        if (*h.kind).is_null() {
            set_kind(c"wmsg".as_ptr().cast(), h);
        }
        if message(text, *h.kept_highlight, false, false, h) && *h.scrolled == 0 {
            keep_message(text, *h.kept_highlight, h);
        }
        *h.did_out = false;
        *h.nowait = true;
        *h.column = 0;
        *crate::input::prompt::prompt_hf::no_wait() -= 1;
        *h.history_off = saved;
    }
}
unsafe fn confirm_message(h: &Host) {
    unsafe {
        *h.confirm_used += 1;
        if !(*h.confirm_text).is_null() {
            set_kind(c"confirm".as_ptr().cast(), h);
            puts(*h.confirm_text, retired::HLF_M, false, h);
        }
        *h.confirm_used -= 1;
    }
}
unsafe fn repeat(h: &Host) {
    unsafe {
        if *(*h.ui).extensions.add(4) {
            return;
        }
        if *h.state == retired::MODE_ASKMORE {
            more_message(true, h);
            *h.message_row = *h.rows - 1;
        } else if *h.state & h.command_mode != 0 && !(*h.confirm_text).is_null() {
            confirm_message(h);
            *h.message_row = *h.rows - 1;
        } else if *h.state == retired::MODE_EXTERNCMD {
            crate::ui::reovim_ui_grid_cursor_goto(1, *h.message_row, *h.column, h.ui);
        } else if *h.state == retired::MODE_HITRETURN || *h.state == retired::MODE_SETWSIZE {
            if *h.message_row == *h.rows - 1 {
                *h.did_out = false;
                *h.column = 0;
                if *h.silent == 0 {
                    clear_eos(h);
                }
            }
            hit_return(false, h);
            *h.message_row = *h.rows - 1;
        }
    }
}
unsafe fn show_scroll(h: &Host) {
    unsafe {
        if *(*h.ui).extensions.add(4) {
            let mut command: crate::value::expression::evaluator::userfunc::ExCommand =
                core::mem::zeroed();
            command.arg = c"".as_ptr().cast_mut().cast();
            command.skip = 1;
            history_command(&mut command, h);
            return;
        }
        let chunk = line_start(*h.scroll_last);
        if chunk.is_null() || (*chunk).previous.is_null() {
            crate::ui::reovim_vim_beep(retired::K_OPT_BO_FLAG_MESS, h.ui);
        } else {
            more_prompt(i32::from(b'G'), h);
            wait_return(0, h);
        }
    }
}
export!(reovim_give_warning,(text:*const u8,highlight:bool,history:bool)->(),h,{warning(text,highlight,history,h)});
export!(reovim_display_confirm_msg,()->(),h,{confirm_message(h)});
export!(reovim_repeat_message,()->(),h,{repeat(h)});
export!(reovim_show_sb_text,()->(),h,{show_scroll(h)});

unsafe fn copy_character(text: *const u8, output: *mut u8, lower: bool, h: &Host) -> i32 {
    unsafe {
        if lower {
            let code = crate::value::mbyte::reovim_mb_tolower(
                crate::utf8::reovim_utf_ptr2char(text),
                h.mbyte,
            );
            crate::unicode::reovim_utf_char2bytes(code, output)
        } else {
            let len = cluster(text, 0, false, h);
            ptr::copy(text, output, len as usize);
            len
        }
    }
}
unsafe fn dialog_alloc(
    text: *const u8,
    buttons: *const u8,
    hotkeys: *mut bool,
    h: &Host,
) -> *mut u8 {
    unsafe {
        let mut hotkey_length = retired::MB_MAXBYTES;
        *hotkeys = false;
        let mut button_length = 0;
        let mut index = 0;
        let mut cursor = buttons;
        while *cursor != 0 {
            if *cursor == 10 {
                button_length += 3;
                hotkey_length += retired::MB_MAXBYTES;
                if index < 29 {
                    index += 1;
                    *hotkeys.add(index) = false;
                }
            } else if *cursor == b'&' {
                cursor = cursor.add(1);
                button_length += 1;
                if index < 29 {
                    *hotkeys.add(index) = true;
                }
            }
            cursor = cursor.add(crate::utf8::reovim_utf_ptr2len(cursor) as usize);
        }
        let text_length = crate::garray::string_len(text) + 3;
        button_length += crate::garray::string_len(buttons) + 3;
        hotkey_length += 1;
        if !*hotkeys {
            button_length += 2;
        }
        *h.confirm_text = ((*h.allocation).malloc)(text_length).cast();
        snprintf(
            *h.confirm_text,
            text_length,
            if *(*h.ui).extensions.add(4) {
                c"%s".as_ptr().cast()
            } else {
                c"\n%s\n".as_ptr().cast()
            },
            text,
        );
        ((*h.allocation).free)((*h.confirm_buttons).cast());
        *h.confirm_buttons = ((*h.allocation).malloc)(button_length).cast();
        ((*h.allocation).malloc)(hotkey_length as usize).cast()
    }
}
unsafe fn confirm_hotkeys(
    buttons: *const u8,
    mut default: i32,
    hotkeys: *const bool,
    mut output: *mut u8,
    h: &Host,
) {
    unsafe {
        *output.add(copy_character(buttons, output, true, h) as usize) = 0;
        let mut first = !*hotkeys;
        let mut message = *h.confirm_buttons;
        let mut index = 0;
        let mut cursor = buttons;
        while *cursor != 0 {
            if *cursor == 10 {
                *message = b',';
                message = message.add(1);
                *message = b' ';
                message = message.add(1);
                output = output.add(crate::garray::string_len(output));
                *output.add(copy_character(cursor.add(1), output, true, h) as usize) = 0;
                if default != 0 {
                    default -= 1;
                }
                if index < 29 {
                    index += 1;
                    if !*hotkeys.add(index) {
                        first = true;
                    }
                }
            } else if *cursor == b'&' || first {
                if *cursor == b'&' {
                    cursor = cursor.add(1);
                }
                first = false;
                if *cursor == b'&' {
                    *message = *cursor;
                    message = message.add(1);
                } else {
                    *message = if default == 1 { b'[' } else { b'(' };
                    message = message.add(1);
                    message = message.add(copy_character(cursor, message, false, h) as usize);
                    *message = if default == 1 { b']' } else { b')' };
                    message = message.add(1);
                    *output.add(copy_character(cursor, output, true, h) as usize) = 0;
                }
            } else {
                message = message.add(copy_character(cursor, message, false, h) as usize);
            }
            cursor = cursor.add(crate::utf8::reovim_utf_ptr2len(cursor) as usize);
        }
        *message = b':';
        *message.add(1) = b' ';
        *message.add(2) = 0;
    }
}
unsafe fn show_dialog(text: *const u8, buttons: *const u8, default: i32, h: &Host) -> *mut u8 {
    unsafe {
        let mut hotkeys = [false; 30];
        let output = dialog_alloc(text, buttons, hotkeys.as_mut_ptr(), h);
        confirm_hotkeys(buttons, default, hotkeys.as_ptr(), output, h);
        confirm_message(h);
        output
    }
}
unsafe fn dialog(
    text: *const u8,
    buttons: *const u8,
    default: i32,
    ex_command: bool,
    h: &Host,
) -> i32 {
    unsafe {
        if *h.silent_mode {
            return default;
        }
        let saved_silent = *h.silent;
        let old_state = *h.state;
        *h.silent = 0;
        *crate::input::prompt::prompt_hf::no_wait() += 1;
        let hotkeys = show_dialog(text, buttons, default, h);
        let result;
        loop {
            if *(*h.ui).count == 0
                && crate::input::os::reovim_input_available(crate::input::prompt::prompt_hf::os())
                    == 0
            {
                result = default;
                break;
            }
            let code = crate::input::prompt::reovim_prompt_for_input(
                *h.confirm_buttons,
                retired::HLF_M,
                true,
                ptr::null_mut(),
                h.prompt_input,
            );
            if matches!(code, 13 | 0) {
                result = default;
                break;
            }
            if matches!(code, 3 | 27) {
                result = 0;
                break;
            }
            if code < 0 {
                *h.did_out = false;
                *h.did_any = false;
                continue;
            }
            if code == 58 && ex_command {
                result = default;
                crate::input::buffer::reovim_ins_char_typebuf(
                    58,
                    0,
                    false,
                    crate::input::prompt::prompt_hf::buffers(),
                );
                break;
            }
            let code = crate::value::mbyte::reovim_mb_tolower(code, h.mbyte);
            let mut selected = 1;
            let mut index = 0;
            while *hotkeys.add(index) != 0 {
                if crate::utf8::reovim_utf_ptr2char(hotkeys.add(index)) == code {
                    break;
                }
                index += cluster(hotkeys.add(index), 0, false, h) as usize;
                selected += 1;
            }
            if *hotkeys.add(index) != 0 {
                result = selected;
                break;
            }
            *h.did_out = false;
            *h.did_any = false;
        }
        ((*h.allocation).free)(hotkeys.cast());
        ((*h.allocation).free)((*h.confirm_text).cast());
        *h.confirm_text = ptr::null_mut();
        *h.silent = saved_silent;
        *h.state = old_state;
        (*h.prompt_input).set_mouse();
        *crate::input::prompt::prompt_hf::no_wait() -= 1;
        *h.wait_return = false;
        *h.error_displayed = false;
        *h.command_row = *h.message_row;
        *h.column = 0;
        if *h.silent == 0 {
            clear_eos(h);
        }
        *h.lines_left = -1;
        result
    }
}
unsafe fn yesno(text: *const u8, default: i32, kind: usize, h: &Host) -> i32 {
    unsafe {
        let labels = match kind {
            0 => c"&Yes\n&No",
            1 => c"&Yes\n&No\n&Cancel",
            _ => c"&Yes\n&No\nSave &All\n&Discard All\n&Cancel",
        };
        let result = dialog(
            text,
            (crate::input::prompt::prompt_hf::translate)(labels.as_ptr().cast()),
            default,
            false,
            h,
        );
        match result {
            1 => retired::DIALOG_RESULTS[0],
            2 => retired::DIALOG_RESULTS[1],
            3 if kind == 2 => retired::DIALOG_RESULTS[3],
            4 if kind == 2 => retired::DIALOG_RESULTS[4],
            _ if kind == 0 => retired::DIALOG_RESULTS[1],
            _ => retired::DIALOG_RESULTS[2],
        }
    }
}
export!(reovim_copy_char,(text:*const u8,output:*mut u8,lower:bool)->i32,h,{copy_character(text,output,lower,h)});
export!(reovim_console_dialog_alloc,(text:*const u8,buttons:*const u8,hotkeys:*mut bool)->*mut u8,h,{dialog_alloc(text,buttons,hotkeys,h)});
export!(reovim_copy_confirm_hotkeys,(buttons:*const u8,default:i32,hotkeys:*const bool,output:*mut u8)->(),h,{confirm_hotkeys(buttons,default,hotkeys,output,h)});
export!(reovim_msg_show_console_dialog,(text:*const u8,buttons:*const u8,default:i32)->*mut u8,h,{show_dialog(text,buttons,default,h)});
export!(reovim_do_dialog,(_kind:i32,_title:*const u8,text:*const u8,buttons:*const u8,default:i32,_field:*const u8,ex_command:i32)->i32,h,{dialog(text,buttons,default,ex_command!=0,h)});
export!(reovim_vim_dialog_yesno,(_kind:i32,_title:*mut u8,text:*mut u8,default:i32)->i32,h,{yesno(text,default,0,h)});
export!(reovim_vim_dialog_yesnocancel,(_kind:i32,_title:*mut u8,text:*mut u8,default:i32)->i32,h,{yesno(text,default,1,h)});
export!(reovim_vim_dialog_yesnoallcancel,(_kind:i32,_title:*mut u8,text:*mut u8,default:i32)->i32,h,{yesno(text,default,2,h)});

unsafe fn list_chars(h: &Host) -> *const crate::options::ListChars {
    unsafe {
        (*(*(*h.grids).windows).current_win)
            .cast::<u8>()
            .add(retired::LIST_OFFSETS[1])
            .cast()
    }
}
fn ascii_character(byte: u8) -> u32 {
    u32::from_ne_bytes([byte, 0, 0, 0])
}
unsafe fn print_line(mut text: *const u8, mut list: bool, h: &Host) {
    unsafe {
        let mut col = 0;
        let mut extra = 0;
        let mut extra_char = 0;
        let mut final_char = 0;
        let mut extra_text = ptr::null::<u8>();
        let mut highlight = 0;
        let mut lead = ptr::null::<u8>();
        let mut spaces = false;
        let mut space_position = 0;
        let mut trail = ptr::null::<u8>();
        let window = *(*(*h.grids).windows).current_win;
        if window
            .cast::<u8>()
            .add(retired::LIST_OFFSETS[0])
            .cast::<i32>()
            .read()
            != 0
        {
            list = true;
        }
        if list {
            let chars = &*list_chars(h);
            if chars.trail != 0 {
                trail = text.add(crate::garray::string_len(text));
                while trail > text && matches!(*trail.sub(1), b' ' | b'\t') {
                    trail = trail.sub(1);
                }
            }
            if chars.lead != 0 || !chars.leadmultispace.is_null() || chars.leadtab1 != 0 {
                lead = text;
                while matches!(*lead, b' ' | b'\t') {
                    lead = lead.add(1);
                }
                if *lead == 0 {
                    lead = ptr::null();
                }
            }
        }
        if *text == 0 && !(list && (*list_chars(h)).eol != 0) {
            put_character(32, 0, h);
        }
        loop {
            if *h.interrupt {
                break;
            }
            let sc;
            if extra > 0 {
                extra -= 1;
                if extra == 0 && final_char != 0 {
                    sc = final_char;
                } else if extra_char != 0 {
                    sc = extra_char;
                } else {
                    debug_assert!(!extra_text.is_null());
                    sc = ascii_character(*extra_text);
                    extra_text = extra_text.add(1);
                }
            } else {
                let length = cluster(text, 0, false, h);
                if length > 1 {
                    col += unicode_cells(text, h);
                    let mut buffer = [0u8; 22];
                    let chars = &*list_chars(h);
                    if length >= retired::MB_MAXBYTES {
                        buffer[0] = b'?';
                    } else if chars.nbsp != 0
                        && list
                        && matches!(crate::utf8::reovim_utf_ptr2char(text), 160 | 0x202f)
                    {
                        crate::grid::controller::abi::reovim_grid_schar_get(
                            buffer.as_mut_ptr(),
                            chars.nbsp,
                            h.grids,
                        );
                    } else {
                        ptr::copy(text, buffer.as_mut_ptr(), length as usize);
                        buffer[length as usize] = 0;
                    }
                    puts(buffer.as_ptr(), 0, false, h);
                    text = text.add(length as usize);
                    continue;
                }
                highlight = 0;
                let code = *text;
                text = text.add(1);
                if code >= 128 {
                    let o = &*h.options;
                    let width = (o.unicode_width_options)();
                    col += crate::unicode::reovim_utf_char2cells(
                        i32::from(code),
                        &width,
                        o.unicode_property,
                    );
                    put_character(i32::from(code), 0, h);
                    continue;
                }
                extra_char = 0;
                final_char = 0;
                if list {
                    spaces = code == b' ' && (*text == b' ' || (col > 0 && *text.sub(2) == b' '));
                    if !spaces {
                        space_position = 0;
                    }
                }
                let chars = &*list_chars(h);
                if code == b'\t' && (!list || chars.tab1 != 0) {
                    let buffer = *(*(*h.grids).windows).current_buf;
                    let ts = buffer
                        .cast::<u8>()
                        .add(retired::LIST_OFFSETS[2])
                        .cast::<i64>()
                        .read();
                    let vts = buffer
                        .cast::<u8>()
                        .add(retired::LIST_OFFSETS[3])
                        .cast::<*const i32>()
                        .read();
                    extra = crate::render::reovim_tabstop_padding(col, ts, vts) - 1;
                    if !list {
                        sc = ascii_character(b' ');
                        extra_char = sc;
                    } else {
                        let (first, second, last) =
                            if !lead.is_null() && text <= lead && chars.leadtab1 != 0 {
                                (chars.leadtab1, chars.leadtab2, chars.leadtab3)
                            } else {
                                (chars.tab1, chars.tab2, chars.tab3)
                            };
                        sc = if extra == 0 && last != 0 { last } else { first };
                        extra_char = second;
                        final_char = last;
                        highlight = retired::HLF_0;
                    }
                } else if code == 0 && list && chars.eol != 0 {
                    extra_text = c"".as_ptr().cast();
                    extra = 1;
                    sc = chars.eol;
                    highlight = retired::HLF_AT;
                    text = text.sub(1);
                } else if code != 0 && *(*h.text).chartab.add(code as usize) & 7 > 1 {
                    extra = i32::from(*(*h.text).chartab.add(code as usize) & 7) - 1;
                    extra_text = translated(i32::from(code), true, h);
                    sc = ascii_character(*extra_text);
                    extra_text = extra_text.add(1);
                    highlight = retired::HLF_0;
                } else if code == b' ' {
                    if !lead.is_null() && text <= lead && spaces && !chars.leadmultispace.is_null()
                    {
                        sc = *chars.leadmultispace.add(space_position);
                        space_position += 1;
                        if *chars.leadmultispace.add(space_position) == 0 {
                            space_position = 0;
                        }
                        highlight = retired::HLF_0;
                    } else if !lead.is_null() && text <= lead && chars.lead != 0 {
                        sc = chars.lead;
                        highlight = retired::HLF_0;
                    } else if !trail.is_null() && text > trail {
                        sc = chars.trail;
                        highlight = retired::HLF_0;
                    } else if spaces && !chars.multispace.is_null() {
                        sc = *chars.multispace.add(space_position);
                        space_position += 1;
                        if *chars.multispace.add(space_position) == 0 {
                            space_position = 0;
                        }
                        highlight = retired::HLF_0;
                    } else if list && chars.space != 0 {
                        sc = chars.space;
                        highlight = retired::HLF_0;
                    } else {
                        sc = ascii_character(b' ');
                    }
                } else {
                    sc = ascii_character(code);
                }
            }
            if sc == 0 {
                break;
            }
            let mut buffer = [0u8; 32];
            crate::grid::controller::abi::reovim_grid_schar_get(buffer.as_mut_ptr(), sc, h.grids);
            puts(buffer.as_ptr(), highlight, false, h);
            col += 1;
        }
        if *h.silent == 0 {
            clear_eos(h);
        }
    }
}
unsafe fn home_message(name: *const u8, highlight: i32, h: &Host) {
    unsafe {
        let text = retired::home_replace_save(ptr::null_mut(), name);
        outtrans_len(
            text,
            crate::garray::string_len(text) as i32,
            highlight,
            false,
            h,
        );
        ((*h.allocation).free)(text.cast());
    }
}
export!(reovim_msg_prt_line,(text:*const u8,list:bool)->(),h,{print_line(text,list,h)});
export!(reovim_msg_home_replace,(name:*const u8)->(),h,{home_message(name,0,h)});
export!(reovim_msg_home_replace_hl,(name:*const u8,highlight:i32)->(),h,{home_message(name,highlight,h)});

unsafe fn abort_formatted(h: &Host) {
    unsafe {
        if retired::ABORT_INTERNAL {
            put_character(10, 0, h);
            crate::ui::reovim_ui_flush(h.ui);
            std::process::abort();
        }
    }
}
unsafe fn schedule_error(multiple: bool, h: &Host) {
    unsafe {
        let text = crate::allocation::reovim_xstrdup(h.io_buffer, h.allocation);
        retired::reovim_message_schedule(text, multiple);
    }
}
export!(reovim_message_format,(output:*mut u8,capacity:usize,format:*const u8,context:*mut c_void)->(),h,{crate::format::output::reovim_vsnprintf_typval(output,capacity,format,context,ptr::null_mut(),h.formatter);});
export!(reovim_smsg,(highlight:i32)->i32,h,{i32::from(message(h.io_buffer,highlight,false,false,h))});
export!(reovim_smsg_keep,(highlight:i32)->i32,h,{i32::from(message(h.io_buffer,highlight,true,false,h))});
export!(reovim_swmsg,(highlight:bool)->(),h,{warning(h.io_buffer,highlight,true,h)});
export!(reovim_semsg,()->bool,h,{error(h.error_buffer,c"emsg".as_ptr().cast(),h.error_highlight,false,h)});
export!(reovim_semsgv,()->bool,h,{error(h.error_buffer,c"emsg".as_ptr().cast(),h.error_highlight,false,h)});
export!(reovim_semsg_multiline,(kind:*const u8)->bool,h,{error(h.multiline_buffer,kind,h.error_highlight,true,h)});
export!(reovim_siemsg,()->(),h,{error(h.error_buffer,c"emsg".as_ptr().cast(),h.error_highlight,false,h);abort_formatted(h);});
export!(reovim_msg_schedule_semsg,()->(),h,{schedule_error(false,h)});
export!(reovim_msg_schedule_semsg_multiline,()->(),h,{schedule_error(true,h)});

unsafe fn typed_format(
    output: *mut u8,
    capacity: usize,
    format: *const u8,
    value: crate::value::Value,
    h: &Host,
) {
    unsafe {
        let mut args = [
            value,
            crate::value::Value {
                kind: 0,
                lock: 0,
                data: crate::value::Payload { number: 0 },
            },
        ];
        crate::format::output::reovim_vsnprintf_typval(
            output,
            capacity,
            format,
            ptr::null_mut(),
            args.as_mut_ptr(),
            h.formatter,
        );
    }
}
pub(crate) unsafe fn typed_error(format: *const u8, text: *const u8, internal: bool, h: &Host) {
    unsafe {
        typed_error_value(
            format,
            crate::value::Value {
                kind: 2,
                lock: 0,
                data: crate::value::Payload {
                    string: text.cast_mut(),
                },
            },
            internal,
            h,
        )
    }
}
pub(crate) unsafe fn typed_error_value(
    format: *const u8,
    value: crate::value::Value,
    internal: bool,
    h: &Host,
) {
    unsafe {
        if error_not_now(h) {
            return;
        }
        let format = (crate::input::prompt::prompt_hf::translate)(format);
        typed_format(h.error_buffer, h.io_capacity, format, value, h);
        error(
            h.error_buffer,
            c"emsg".as_ptr().cast(),
            h.error_highlight,
            false,
            h,
        );
        if internal {
            abort_formatted(h);
        }
    }
}

unsafe fn more_lines(n: i32, h: &Host) {
    unsafe {
        if *h.global_busy != 0 || !reovim_messaging(h) || (!(*h.kept).is_null() && !*h.kept_more) {
            return;
        }
        let count = n.wrapping_abs();
        if i64::from(count) <= *h.report {
            return;
        }
        let (one, many) = if n > 0 {
            (c"%d more line", c"%d more lines")
        } else {
            (c"%d line less", c"%d fewer lines")
        };
        let format =
            retired::reovim_message_plural(one.as_ptr().cast(), many.as_ptr().cast(), count);
        typed_format(
            h.line_buffer,
            retired::MSG_BUF_LEN,
            format,
            crate::value::Value {
                kind: 1,
                lock: 0,
                data: crate::value::Payload {
                    number: i64::from(count),
                },
            },
            h,
        );
        if *h.interrupt {
            let suffix =
                (crate::input::prompt::prompt_hf::translate)(c" (Interrupted)".as_ptr().cast());
            let used = crate::garray::string_len(h.line_buffer);
            let copied = crate::garray::string_len(suffix).min(retired::MSG_BUF_LEN - 1 - used);
            ptr::copy_nonoverlapping(suffix, h.line_buffer.add(used), copied);
            *h.line_buffer.add(used + copied) = 0;
        }
        if message(h.line_buffer, 0, false, false, h) {
            keep_message(h.line_buffer, 0, h);
            *h.kept_more = true;
        }
    }
}
unsafe fn progress(
    mut text: *mut u8,
    id: *const u8,
    status: *const u8,
    highlight: i32,
    history: bool,
    trunc: bool,
    h: &Host,
) -> *mut u8 {
    unsafe {
        if history && (!trunc || *(*h.ui).extensions.add(4)) {
            add_history(text, -1, 0, h);
        }
        if trunc {
            text = may_truncate(false, text, h);
        }
        let mut chunk = [
            string_object(api_string(text)),
            integer(i64::from(highlight)),
        ];
        let mut chunks = [array_object(crate::decoration::ApiArray {
            size: 2,
            capacity: 2,
            items: chunk.as_mut_ptr(),
        })];
        retired::reovim_api_indirect_reovim_message_echo(
            crate::decoration::ApiArray {
                size: 1,
                capacity: 1,
                items: chunks.as_mut_ptr(),
            },
            id,
            status,
        );
        crate::ui::reovim_ui_flush(h.ui);
        text
    }
}
unsafe fn progress_autocmd(
    id: crate::decoration::ApiObject,
    message: Highlighted,
    data: *mut MessageData,
    h: &Host,
) {
    unsafe {
        if !retired::reovim_message_has_progress() {
            return;
        }
        let mut messages = crate::decoration::ApiArray {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        for i in 0..message.size {
            array_push(
                &mut messages,
                string_object((*message.items.add(i)).text),
                h,
            );
        }
        let nil = crate::decoration::ApiObject {
            kind: 0,
            data: crate::decoration::ApiData { integer: 0 },
        };
        let mut pairs = [crate::decoration::ApiPair {
            key: api_string(c"".as_ptr().cast()),
            value: nil,
        }; 7];
        pairs[0] = crate::decoration::ApiPair {
            key: api_string(c"id".as_ptr().cast()),
            value: id,
        };
        pairs[1] = crate::decoration::ApiPair {
            key: api_string(c"text".as_ptr().cast()),
            value: array_object(messages),
        };
        let mut size = 2;
        let mut source = c"".as_ptr().cast();
        if !data.is_null() {
            let d = &*data;
            let values = [
                integer(d.percent),
                string_object(d.source),
                string_object(d.status),
                string_object(d.title),
                crate::decoration::ApiObject {
                    kind: 6,
                    data: crate::decoration::ApiData { dict: d.data },
                },
            ];
            let keys = [c"percent", c"source", c"status", c"title", c"data"];
            for i in 0..5 {
                pairs[i + 2] = crate::decoration::ApiPair {
                    key: api_string(keys[i].as_ptr().cast()),
                    value: values[i],
                };
            }
            size = 7;
            if d.source.size > 0 {
                source = d.source.data;
            }
        }
        let mut event = crate::decoration::ApiObject {
            kind: 6,
            data: crate::decoration::ApiData {
                dict: crate::decoration::ApiDict {
                    size,
                    capacity: 7,
                    items: pairs.as_mut_ptr(),
                },
            },
        };
        retired::reovim_message_progress_event(source, &mut event);
        ((*h.allocation).free)(messages.items.cast());
    }
}
export!(reovim_emsg_invreg,(name:i32)->(),h,{let text=translated(name,false,h);typed_error(c"E354: Invalid register name: '%s'".as_ptr().cast(),text,false,h)});
export!(reovim_internal_error,(where_:*const u8)->(),h,{typed_error((&raw const retired::e_intern2).cast(),where_,true,h)});
export!(reovim_msgmore,(n:i32)->(),h,{more_lines(n,h)});
export!(reovim_msg_progress,(text:*mut u8,id:*const u8,status:*const u8,highlight:i32,history:bool,trunc:bool)->*mut u8,h,{progress(text,id,status,highlight,history,trunc,h)});
export!(reovim_do_autocmd_progress,(id:crate::decoration::ApiObject,message:Highlighted,data:*mut MessageData)->(),h,{progress_autocmd(id,message,data,h)});

pub(crate) unsafe fn schedule_typed(
    format: *const u8,
    args: *mut crate::value::Value,
    multiple: bool,
    h: &Host,
) {
    unsafe {
        crate::format::output::reovim_vsnprintf_typval(
            h.io_buffer,
            h.io_capacity,
            format,
            ptr::null_mut(),
            args,
            h.formatter,
        );
        schedule_error(multiple, h);
    }
}

// The fixed "%s" scheduling bridge only copies bytes into IOSIZE before queueing.
// Preserve its truncation and owned queue payload without invoking a formatter.
pub(crate) unsafe fn schedule_text(text: *const u8, multiple: bool, h: &Host) {
    unsafe {
        let length = crate::garray::string_len(text).min(h.io_capacity - 1);
        ptr::copy(text, h.io_buffer, length);
        *h.io_buffer.add(length) = 0;
        schedule_error(multiple, h);
    }
}

impl Host {
    #[inline]
    pub(crate) unsafe fn mouse_position(&self) {
        unsafe {
            let _ = crate::cursor::mouse::jump::reovim_jump_to_mouse(
                8,
                core::ptr::null_mut(),
                0,
                self.jump_owner,
            );
        }
    }
}

/// Copies literal message bytes into `dst` as a NUL-terminated string,
/// truncating to `dst.len() - 1` without interpreting any `%` format specifiers.
pub(crate) fn copy_fixed_message(dst: &mut [u8], text: &[u8]) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let len = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let copied = len.min(dst.len() - 1);
    dst[..copied].copy_from_slice(&text[..copied]);
    dst[copied] = 0;
    copied
}

pub(crate) enum FormatArg {
    Str(*const u8),
    Signed(i64),
    Unsigned(u64),
    Float(f64),
}

unsafe fn format_values(
    dst: *mut u8,
    capacity: usize,
    format: *const u8,
    args: &[FormatArg],
    h: &Host,
) -> i32 {
    debug_assert!(args.len() < 8);
    let mut values = [crate::value::Value {
        kind: 0,
        lock: 0,
        data: crate::value::Payload { number: 0 },
    }; 8];
    for (slot, arg) in values.iter_mut().zip(args) {
        *slot = match *arg {
            FormatArg::Str(text) => crate::value::Value {
                kind: 2,
                lock: 0,
                data: crate::value::Payload {
                    string: if text.is_null() {
                        c"[NULL]".as_ptr().cast_mut().cast()
                    } else {
                        text.cast_mut()
                    },
                },
            },
            FormatArg::Signed(number) => crate::value::Value {
                kind: 1,
                lock: 0,
                data: crate::value::Payload { number },
            },
            FormatArg::Unsigned(number) => crate::value::Value {
                kind: 1,
                lock: 0,
                data: crate::value::Payload {
                    number: number as i64,
                },
            },
            FormatArg::Float(number) => crate::value::Value {
                kind: 6,
                lock: 0,
                data: crate::value::Payload { float: number },
            },
        };
    }
    unsafe {
        crate::format::output::reovim_vsnprintf_typval(
            dst,
            capacity,
            format,
            ptr::null_mut(),
            values.as_mut_ptr(),
            h.formatter,
        )
    }
}

pub(crate) unsafe fn copy_bytes_to_buf(dst: *mut u8, capacity: usize, text: &[u8]) -> usize {
    if capacity == 0 || dst.is_null() {
        return 0;
    }
    let slice = unsafe { core::slice::from_raw_parts_mut(dst, capacity) };
    copy_fixed_message(slice, text)
}

pub(crate) unsafe fn append_bytes_to_buf(dst: *mut u8, capacity: usize, text: &[u8]) -> usize {
    if capacity == 0 || dst.is_null() {
        return 0;
    }
    let len = unsafe { core::ffi::CStr::from_ptr(dst.cast()).count_bytes() };
    let remaining = capacity.saturating_sub(len);
    if remaining == 0 {
        return 0;
    }
    let slice = unsafe { core::slice::from_raw_parts_mut(dst.add(len), remaining) };
    copy_fixed_message(slice, text)
}

pub(crate) unsafe fn format_to_buf(
    dst: *mut u8,
    capacity: usize,
    format: *const u8,
    args: &[FormatArg],
) -> i32 {
    unsafe { format_values(dst, capacity, format, args, &reovim_message_core_host) }
}

pub(crate) unsafe fn format_to_buf_safelen(
    dst: *mut u8,
    capacity: usize,
    format: *const u8,
    args: &[FormatArg],
) -> usize {
    if capacity == 0 {
        return 0;
    }
    let printed = unsafe { format_values(dst, capacity, format, args, &reovim_message_core_host) };
    if printed < 0 {
        unsafe { *dst = 0 };
        0
    } else {
        (printed as usize).min(capacity - 1)
    }
}

pub(crate) unsafe fn emsg(text: *const u8) -> bool {
    unsafe { reovim_emsg(text, &raw const reovim_message_core_host) }
}

pub(crate) unsafe fn msg_putchar(code: i32) {
    unsafe { reovim_msg_putchar(code, &raw const reovim_message_core_host) }
}

pub(crate) unsafe fn semsg_bytes(text: &[u8]) -> bool {
    unsafe {
        let h = &reovim_message_core_host;
        if error_not_now(h) {
            return true;
        }
        let dst = core::slice::from_raw_parts_mut(h.error_buffer, h.io_capacity);
        copy_fixed_message(dst, text);
        error(
            h.error_buffer,
            c"emsg".as_ptr().cast(),
            h.error_highlight,
            false,
            h,
        )
    }
}

pub(crate) unsafe fn siemsg_bytes(text: &[u8]) {
    unsafe {
        let h = &reovim_message_core_host;
        if error_not_now(h) {
            return;
        }
        let dst = core::slice::from_raw_parts_mut(h.error_buffer, h.io_capacity);
        copy_fixed_message(dst, text);
        error(
            h.error_buffer,
            c"emsg".as_ptr().cast(),
            h.error_highlight,
            false,
            h,
        );
        abort_formatted(h);
    }
}

pub(crate) unsafe fn smsg_bytes(highlight: i32, text: &[u8]) -> i32 {
    unsafe {
        let h = &reovim_message_core_host;
        let dst = core::slice::from_raw_parts_mut(h.io_buffer, h.io_capacity);
        copy_fixed_message(dst, text);
        i32::from(message(h.io_buffer, highlight, false, false, h))
    }
}

pub(crate) unsafe fn smsg_keep_bytes(highlight: i32, text: &[u8]) -> i32 {
    unsafe {
        let h = &reovim_message_core_host;
        let dst = core::slice::from_raw_parts_mut(h.io_buffer, h.io_capacity);
        copy_fixed_message(dst, text);
        i32::from(message(h.io_buffer, highlight, true, false, h))
    }
}

pub(crate) unsafe fn semsg_fmt(format: *const u8, args: &[FormatArg]) -> bool {
    unsafe {
        let h = &reovim_message_core_host;
        if error_not_now(h) {
            return true;
        }
        format_values(h.error_buffer, h.io_capacity, format, args, h);
        error(
            h.error_buffer,
            c"emsg".as_ptr().cast(),
            h.error_highlight,
            false,
            h,
        )
    }
}

pub(crate) unsafe fn smsg_fmt(highlight: i32, format: *const u8, args: &[FormatArg]) -> i32 {
    unsafe {
        let h = &reovim_message_core_host;
        format_values(h.io_buffer, h.io_capacity, format, args, h);
        i32::from(message(h.io_buffer, highlight, false, false, h))
    }
}

pub(crate) unsafe fn semsg_multiline_bytes(kind: *const u8, text: &[u8]) -> bool {
    unsafe {
        let h = &reovim_message_core_host;
        if error_not_now(h) {
            return true;
        }
        let dst = core::slice::from_raw_parts_mut(h.multiline_buffer, h.multiline_capacity);
        copy_fixed_message(dst, text);
        error(h.multiline_buffer, kind, h.error_highlight, true, h)
    }
}

pub(crate) unsafe fn semsg_multiline_fmt(
    kind: *const u8,
    format: *const u8,
    args: &[FormatArg],
) -> bool {
    unsafe {
        let h = &reovim_message_core_host;
        if error_not_now(h) {
            return true;
        }
        format_values(h.multiline_buffer, h.multiline_capacity, format, args, h);
        error(h.multiline_buffer, kind, h.error_highlight, true, h)
    }
}

#[allow(dead_code)]
pub(crate) unsafe fn swmsg_bytes(highlight: bool, text: &[u8]) {
    unsafe {
        let h = &reovim_message_core_host;
        let dst = core::slice::from_raw_parts_mut(h.io_buffer, h.io_capacity);
        copy_fixed_message(dst, text);
        warning(h.io_buffer, highlight, true, h);
    }
}

pub(crate) unsafe fn msg_schedule_semsg_bytes(text: &[u8]) {
    unsafe {
        let h = &reovim_message_core_host;
        let dst = core::slice::from_raw_parts_mut(h.io_buffer, h.io_capacity);
        copy_fixed_message(dst, text);
        schedule_error(false, h);
    }
}

#[allow(dead_code)]
pub(crate) unsafe fn msg_schedule_semsg_multiline_bytes(text: &[u8]) {
    unsafe {
        let h = &reovim_message_core_host;
        let dst = core::slice::from_raw_parts_mut(h.io_buffer, h.io_capacity);
        copy_fixed_message(dst, text);
        schedule_error(true, h);
    }
}

/// Zero-allocation stack formatter for OOM and small fixed-buffer messages.
/// Truncates cleanly at `N - 1` bytes, stops at any embedded NUL, and always NUL-terminates.
pub(crate) fn format_into_stack_buf<const N: usize>(
    buf: &mut [u8; N],
    args: core::fmt::Arguments<'_>,
) -> usize {
    struct Writer<'a> {
        buf: &'a mut [u8],
        len: usize,
    }
    impl core::fmt::Write for Writer<'_> {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            let max = self.buf.len().saturating_sub(1);
            let avail = max.saturating_sub(self.len);
            if avail == 0 {
                return Ok(());
            }
            let bytes = s.as_bytes();
            let nul = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            let take = nul.min(avail);
            self.buf[self.len..self.len + take].copy_from_slice(&bytes[..take]);
            self.len += take;
            Ok(())
        }
    }
    if N == 0 {
        return 0;
    }
    let mut w = Writer { buf, len: 0 };
    let _ = core::fmt::Write::write_fmt(&mut w, args);
    let written = w.len;
    buf[written] = 0;
    written
}

// Phase 5 Final-3 Retirement Readiness (`src/nvim/message.c`, 107 exported symbols):
// - 95 non-variadic functions: 100% implemented above as `reovim_*` exports.
// - 8 variadic functions (`smsg`, `smsg_keep`, `swmsg`, `semsg`, `semsg_multiline`,
//   `siemsg`, `msg_schedule_semsg`, `msg_schedule_semsg_multiline`): all 8 now have
//   non-variadic Rust equivalents (`smsg_bytes`/`smsg_fmt`, `smsg_keep_bytes`,
//   `swmsg_bytes`, `semsg_bytes`/`semsg_fmt`, `semsg_multiline_bytes`, `siemsg_bytes`,
//   `msg_schedule_semsg_bytes`, `msg_schedule_semsg_multiline_bytes`).
// - 1 exported data symbol: `msg_hist_last` (move to `message/retired.rs` on C removal).
// - 1 host table: `reovim_message_core_host` (move to `message/retired.rs` on C removal).
// - 2 internal helpers (`reovim_semsgv`, `reovim_message_format`): drop with `message.c`.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_message_percent_literal_not_interpreted_as_format() {
        let mut buf = [0xAAu8; 32];
        let written = copy_fixed_message(&mut buf, b"100% %s %n");
        assert_eq!(written, 10);
        assert_eq!(&buf[..=written], b"100% %s %n\0");

        let mut truncated = [0xAAu8; 7];
        let written = copy_fixed_message(&mut truncated, b"100% %s %n");
        assert_eq!(written, 6);
        assert_eq!(&truncated[..=written], b"100% %\0");

        let mut embedded_nul = [0xAAu8; 16];
        let written = copy_fixed_message(&mut embedded_nul, b"100% %s\0ignored");
        assert_eq!(written, 7);
        assert_eq!(&embedded_nul[..=written], b"100% %s\0");
    }

    #[test]
    fn test_copy_and_append_bytes_to_buf() {
        let mut buf = [0xAAu8; 16];
        let n = unsafe { copy_bytes_to_buf(buf.as_mut_ptr(), buf.len(), b"hello") };
        assert_eq!(n, 5);
        assert_eq!(&buf[..6], b"hello\0");

        let added = unsafe { append_bytes_to_buf(buf.as_mut_ptr(), buf.len(), b" world!") };
        assert_eq!(added, 7);
        assert_eq!(&buf[..13], b"hello world!\0");

        let clipped = unsafe { append_bytes_to_buf(buf.as_mut_ptr(), buf.len(), b"12345") };
        assert_eq!(clipped, 3);
        assert_eq!(&buf[..16], b"hello world!123\0");
    }

    #[test]
    fn test_format_into_stack_buf() {
        let mut buf = [0xAAu8; 64];
        let n = format_into_stack_buf(
            &mut buf,
            format_args!("E342: Out of memory!  (allocating {} bytes)", 4096u64),
        );
        assert_eq!(&buf[..n], b"E342: Out of memory!  (allocating 4096 bytes)");
        assert_eq!(buf[n], 0);

        let mut small = [0xAAu8; 8];
        let n = format_into_stack_buf(&mut small, format_args!("0123456789"));
        assert_eq!(n, 7);
        assert_eq!(&small, b"0123456\0");
    }

    unsafe extern "C" fn test_malloc(size: usize) -> *mut c_void {
        unsafe { crate::ffi::libc_ext::malloc(size.max(1)) }
    }

    unsafe extern "C" fn test_calloc(count: usize, size: usize) -> *mut c_void {
        unsafe { crate::ffi::libc_ext::calloc(count.max(1), size.max(1)) }
    }

    unsafe extern "C" fn test_realloc(ptr: *mut c_void, size: usize) -> *mut c_void {
        unsafe { crate::ffi::libc_ext::realloc(ptr, size.max(1)) }
    }

    unsafe extern "C" fn test_free(ptr: *mut c_void) {
        unsafe { crate::ffi::libc_ext::free(ptr) }
    }

    unsafe extern "C" fn test_breaks(_a: i32, _b: i32, _state: *mut i32) -> bool {
        true
    }

    unsafe extern "C" fn test_boundclass(_c: i32) -> i32 {
        4
    }

    unsafe extern "C-unwind" fn test_release_scrollback(_all: bool) {}
    unsafe extern "C-unwind" fn test_release_memfiles() -> bool {
        false
    }
    unsafe extern "C" fn test_exit(_msg: *const u8) {}
    unsafe extern "C" fn test_report(_size: usize) {}
    unsafe extern "C-unwind" fn test_check_timestamps(_focus: i32) -> i32 {
        0
    }
    unsafe extern "C" fn test_ui_options(
        _name: crate::decoration::ApiString,
        _value: crate::decoration::ApiObject,
    ) {
    }
    unsafe extern "C" fn test_compose(_a: *const u8, _b: *const u8, _out: *mut i32) -> bool {
        false
    }
    unsafe extern "C" fn test_iscomposing(_c: i32) -> bool {
        false
    }

    unsafe fn test_alloc_host() -> AllocationHost {
        let mut uninit = core::mem::MaybeUninit::<AllocationHost>::zeroed();
        let p = uninit.as_mut_ptr();
        unsafe {
            (*p).malloc = test_malloc;
            (*p).calloc = test_calloc;
            (*p).realloc = test_realloc;
            (*p).free = test_free;
            (*p).release_scrollback = test_release_scrollback;
            (*p).release_memfiles = test_release_memfiles;
            (*p).exit = test_exit;
            (*p).report = test_report;
            uninit.assume_init()
        }
    }

    unsafe fn test_host() -> Host {
        let mut uninit = core::mem::MaybeUninit::<Host>::zeroed();
        let p = uninit.as_mut_ptr();
        unsafe {
            (*p).breaks = test_breaks;
            (*p).check_timestamps = test_check_timestamps;
            uninit.assume_init()
        }
    }

    unsafe fn test_ui_host(extensions: *mut bool) -> crate::ui::UiHost {
        let mut uninit = core::mem::MaybeUninit::<crate::ui::UiHost>::zeroed();
        let p = uninit.as_mut_ptr();
        unsafe {
            (*p).extensions = extensions;
            (*p).options = test_ui_options;
            uninit.assume_init()
        }
    }

    unsafe fn test_mbyte_host() -> crate::value::mbyte::MbyteHost {
        let mut uninit = core::mem::MaybeUninit::<crate::value::mbyte::MbyteHost>::zeroed();
        let p = uninit.as_mut_ptr();
        unsafe {
            (*p).compose = test_compose;
            (*p).boundclass = test_boundclass;
            (*p).iscomposing = test_iscomposing;
            uninit.assume_init()
        }
    }

    #[test]
    fn test_message_history_add_cap_temp_and_silent() {
        unsafe {
            let alloc = test_alloc_host();
            let mut first: *mut History = ptr::null_mut();
            let mut last: *mut History = ptr::null_mut();
            let mut temp: *mut History = ptr::null_mut();
            let mut length: i32 = 0;
            let mut maximum: i32 = 3;
            let mut clear_temp = true;
            let mut history_off = false;
            let mut silent: i32 = 0;
            let mut kind: *const u8 = c"test".as_ptr().cast();
            let mut append = false;
            let mut history_added = false;

            let mut host = test_host();
            host.allocation = &raw const alloc;
            host.first = &raw mut first;
            host.last = &raw mut last;
            host.temporary = &raw mut temp;
            host.length = &raw mut length;
            host.maximum = &raw mut maximum;
            host.clear_temporary = &raw mut clear_temp;
            host.history_off = &raw mut history_off;
            host.silent = &raw mut silent;
            host.kind = &raw mut kind;
            host.append = &raw mut append;
            host.history_added = &raw mut history_added;

            // Empty and newline-only entries are ignored; leading/trailing '\n' stripped.
            for text in [
                c"",
                c"\n",
                c"\n\nalpha\n\n",
                c"한글🙂",
                c"line\nother",
                c"last",
            ] {
                add_history(text.as_ptr().cast(), -1, 1, &host);
            }
            // Maximum is 3: "alpha" was evicted, leaving 3 entries.
            assert_eq!(length, 3);
            let mut collected = Vec::new();
            let mut cur = first;
            while !cur.is_null() {
                if !(*cur).next.is_null() {
                    assert_eq!((*(*cur).next).previous, cur);
                }
                let item = &*(*cur).message.items;
                let s = core::slice::from_raw_parts(item.text.data, item.text.size);
                collected.push(core::str::from_utf8(s).unwrap().to_string());
                cur = (*cur).next;
            }
            assert_eq!(collected, vec!["한글🙂", "line\nother", "last"]);

            // Silent and history_off suppress recording.
            *host.silent = 1;
            add_history(c"suppressed".as_ptr().cast(), -1, 0, &host);
            assert_eq!(length, 3);
            *host.silent = 0;
            *host.history_off = true;
            add_history(c"off".as_ptr().cast(), -1, 0, &host);
            assert_eq!(length, 3);
            *host.history_off = false;

            // Temporary entries are cleared by clear_temporary while permanent remain.
            let data = crate::allocation::reovim_xmemdupz(
                c"temporary".as_ptr().cast(),
                9,
                &raw const alloc,
            )
            .cast();
            let items =
                (alloc.realloc)(ptr::null_mut(), core::mem::size_of::<Chunk>()).cast::<Chunk>();
            items.write(Chunk {
                text: ApiString { data, size: 9 },
                highlight: 2,
            });
            add_highlighted(
                Highlighted {
                    size: 1,
                    capacity: 1,
                    items,
                },
                true,
                &host,
            );
            assert_eq!(length, 3);
            clear_temporary(&host);
            assert_eq!(length, 3);
            clear_history(0, &host);
            assert_eq!(length, 0);
            assert!(first.is_null());
            assert!(last.is_null());
        }
    }

    #[test]
    fn test_message_scrollback_store_cmdline_and_clear() {
        unsafe {
            let alloc = test_alloc_host();
            let mut scroll_last: *mut Scroll = ptr::null_mut();
            let mut scroll_clear: i32 = 0;
            let mut host = test_host();
            host.allocation = &raw const alloc;
            host.scroll_last = &raw mut scroll_last;
            host.scroll_clear = &raw mut scroll_clear;

            let text = b"first\n\xed\x95\x9c\xea\xb8\x80\xf0\x9f\x99\x82\nlast";
            let mut start = text.as_ptr();
            let mut col = 7;
            store_scroll(
                &raw mut start,
                text.as_ptr().add(6),
                2,
                &raw mut col,
                1,
                &host,
            );
            assert_eq!(col, 0);
            col = 3;
            store_scroll(
                &raw mut start,
                text.as_ptr().add(text.len()),
                4,
                &raw mut col,
                0,
                &host,
            );
            assert!(!scroll_last.is_null());
            assert_eq!((*scroll_last).eol, 0);
            assert_eq!((*scroll_last).highlight, 4);

            // start_scroll marks previous line complete and sets scroll_clear = 2.
            start_scroll(&host);
            assert_eq!(scroll_clear, 2);
            assert_eq!((*scroll_last).eol, 1);

            // Unfinished cmdline chunk gets discarded on restart_scroll.
            let draft = b"draft";
            let mut dstart = draft.as_ptr();
            col = 1;
            store_scroll(
                &raw mut dstart,
                draft.as_ptr().add(draft.len()),
                5,
                &raw mut col,
                0,
                &host,
            );
            restart_scroll(&host);
            assert_eq!((*scroll_last).highlight, 4);

            // scroll_clear == 3 (sb_text_end_cmdline) strips leading '\n' on next store.
            scroll_clear = 3;
            let next = b"\nnew";
            let mut nstart = next.as_ptr();
            col = 8;
            store_scroll(
                &raw mut nstart,
                next.as_ptr().add(next.len()),
                3,
                &raw mut col,
                1,
                &host,
            );
            assert_eq!(scroll_clear, 0);
            let stored = core::ffi::CStr::from_ptr(ptr::addr_of!((*scroll_last).text).cast());
            assert_eq!(stored.to_bytes(), b"new");

            clear_scroll(true, &host);
            assert!(scroll_last.is_null());
        }
    }

    #[test]
    fn test_message_policy_messagesopt_changed() {
        unsafe {
            let alloc = test_alloc_host();
            let mut first: *mut History = ptr::null_mut();
            let mut last: *mut History = ptr::null_mut();
            let mut temp: *mut History = ptr::null_mut();
            let mut length: i32 = 0;
            let mut maximum: i32 = 41;
            let mut flags: i32 = 19;
            let mut wait: i32 = 67;
            let mut target: i32 = 5;
            let mut opt_ptr: *mut u8 = ptr::null_mut();

            let mut host = test_host();
            host.allocation = &raw const alloc;
            host.first = &raw mut first;
            host.last = &raw mut last;
            host.temporary = &raw mut temp;
            host.length = &raw mut length;
            host.maximum = &raw mut maximum;
            host.message_flags = &raw mut flags;
            host.message_wait = &raw mut wait;
            host.progress_target = &raw mut target;
            host.messages_option = &raw const opt_ptr;

            // Invalid options from tests/message_contract.py must return 0 and preserve state.
            for invalid in [
                c"",
                c"hit-enter",
                c"history:0",
                c"history:500",
                c"wait:100",
                c"progress:c",
                c"unknown",
                c"history:-1",
                c"history:99999999999999999999999999999",
                c"wait:",
                c"progress:x",
                c"history:1,",
            ] {
                maximum = 41;
                flags = 19;
                wait = 67;
                target = 5;
                ptr::write(&raw mut opt_ptr, invalid.as_ptr().cast_mut().cast());
                assert_eq!(policy(&host), 0, "expected invalid: {invalid:?}");
                assert_eq!((maximum, flags, wait, target), (41, 19, 67, 5));
            }

            // Empty comma-separated segments are skipped by Neovim's parser.
            ptr::write(
                &raw mut opt_ptr,
                c"history:1,,hit-enter".as_ptr().cast_mut().cast(),
            );
            assert_eq!(policy(&host), 1);
            assert_eq!(maximum, 1);
            assert_eq!(flags, retired::POLICY_FLAGS[0] | retired::POLICY_FLAGS[2]);

            // Valid options update all policy fields.
            ptr::write(
                &raw mut opt_ptr,
                c"hit-enter,history:3,progress:c".as_ptr().cast_mut().cast(),
            );
            assert_eq!(policy(&host), 1);
            assert_eq!(maximum, 3);
            assert_eq!(wait, 0);
            assert_eq!(target, 1);
            assert_eq!(
                flags,
                retired::POLICY_FLAGS[0] | retired::POLICY_FLAGS[2] | retired::POLICY_FLAGS[3]
            );

            ptr::write(
                &raw mut opt_ptr,
                c"wait:100,history:50".as_ptr().cast_mut().cast(),
            );
            assert_eq!(policy(&host), 1);
            assert_eq!(maximum, 50);
            assert_eq!(wait, 100);
            assert_eq!(target, 0);
            assert_eq!(flags, retired::POLICY_FLAGS[1] | retired::POLICY_FLAGS[2]);
        }
    }

    #[test]
    fn test_message_dialog_alloc_hotkeys_and_text() {
        unsafe {
            let alloc = test_alloc_host();
            let mut ui_exts = [false; 8];
            let ui_host = test_ui_host(ui_exts.as_mut_ptr());
            let mut confirm_text: *mut u8 = ptr::null_mut();
            let mut confirm_buttons: *mut u8 = ptr::null_mut();

            let mut host = test_host();
            host.allocation = &raw const alloc;
            host.ui = &raw const ui_host;
            host.confirm_text = &raw mut confirm_text;
            host.confirm_buttons = &raw mut confirm_buttons;

            let cases: [(&core::ffi::CStr, &[bool]); 6] = [
                (c"Yes\nNo", &[false, false]),
                (c"&Yes\n&No", &[true, true]),
                (c"예\n아니오", &[false, false]),
                (c"&예\n&아니오", &[true, true]),
                (c"A&&B\nCancel", &[true, false]),
                (c"A\nB\nC\nD", &[false, false, false, false]),
            ];
            for (buttons, expected_flags) in cases {
                let mut has_hotkey = [false; 30];
                let hotkeys_buf = dialog_alloc(
                    c"message".as_ptr().cast(),
                    buttons.as_ptr().cast(),
                    has_hotkey.as_mut_ptr(),
                    &host,
                );
                assert!(!hotkeys_buf.is_null());
                assert!(!confirm_buttons.is_null());
                let text_out = core::ffi::CStr::from_ptr(confirm_text.cast())
                    .to_str()
                    .unwrap();
                assert_eq!(text_out, "\nmessage\n");
                assert_eq!(&has_hotkey[..expected_flags.len()], expected_flags);

                (alloc.free)(hotkeys_buf.cast());
                (alloc.free)(confirm_text.cast());
                (alloc.free)(confirm_buttons.cast());
                confirm_text = ptr::null_mut();
                confirm_buttons = ptr::null_mut();
            }

            // With ext_messages enabled (ui.extensions[4] == true), no surrounding newlines.
            *(*host.ui).extensions.add(4) = true;
            let mut has_hotkey = [false; 30];
            let hotkeys_buf = dialog_alloc(
                c"한글🙂\nother".as_ptr().cast(),
                c"&Yes\n&No".as_ptr().cast(),
                has_hotkey.as_mut_ptr(),
                &host,
            );
            let text_out = core::ffi::CStr::from_ptr(confirm_text.cast())
                .to_str()
                .unwrap();
            assert_eq!(text_out, "한글🙂\nother");
            (alloc.free)(hotkeys_buf.cast());
            (alloc.free)(confirm_text.cast());
            (alloc.free)(confirm_buttons.cast());
        }
    }

    #[test]
    fn test_message_trunc_string_ascii_multibyte_and_alias() {
        unsafe {
            let mut chartab = [1u8; 256];
            chartab[b'\t' as usize] = 2;
            let mut text_host: crate::value::expression::text::TextHost = core::mem::zeroed();
            text_host.chartab = chartab.as_mut_ptr();
            let mbyte_host = test_mbyte_host();
            let arabic: i32 = 0;
            let bidi: i32 = 0;
            let display_flags: u32 = 0;

            let mut host = test_host();
            host.text = &raw const text_host;
            host.mbyte = &raw const mbyte_host;
            host.breaks = test_breaks;
            host.arabic = &raw const arabic;
            host.bidi = &raw const bidi;
            host.display_flags = &raw const display_flags;

            // Empty string
            let mut out = [0x5Au8; 64];
            truncate(c"".as_ptr().cast(), out.as_mut_ptr(), 10, 64, &host);
            assert_eq!(out[0], 0);

            // Short string fits without ellipsis
            truncate(c"abcdef".as_ptr().cast(), out.as_mut_ptr(), 20, 64, &host);
            assert_eq!(
                core::ffi::CStr::from_ptr(out.as_ptr().cast()).to_bytes(),
                b"abcdef"
            );

            // Long ASCII truncated with middle "..."
            let long = c"012345678901234567890123456789";
            truncate(long.as_ptr().cast(), out.as_mut_ptr(), 11, 64, &host);
            assert_eq!(
                core::ffi::CStr::from_ptr(out.as_ptr().cast()).to_bytes(),
                b"0123...6789"
            );

            // In-place aliasing (text == output) matches out-of-place result
            let mut aliased = [0u8; 64];
            aliased[..long.to_bytes_with_nul().len()].copy_from_slice(long.to_bytes_with_nul());
            let ptr_in = aliased.as_ptr();
            truncate(ptr_in, aliased.as_mut_ptr(), 11, 64, &host);
            assert_eq!(
                core::ffi::CStr::from_ptr(aliased.as_ptr().cast()).to_bytes(),
                b"0123...6789"
            );

            // Small capacity never overflows and always NUL-terminates
            let mut tiny = [0x5Au8; 4];
            truncate(long.as_ptr().cast(), tiny.as_mut_ptr(), 11, 4, &host);
            assert_eq!(tiny[3], 0);
        }
    }
}
