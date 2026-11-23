//! Digraph lookup, editing and list construction share Rust kernels directly.
use super::{HistoryFunctionData, InputHost};
use crate::garray::{ArrayHost, GArray};
use crate::value::{List, Value, ValueHost};
use core::ffi::{CStr, c_void};
use core::ptr;
pub mod retired;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Digraph {
    pub first: u8,
    pub second: u8,
    pub result: i32,
}
#[repr(C)]
pub struct Header {
    pub start: i32,
    pub text: *const u8,
}
#[repr(C)]
pub struct DigraphHost {
    pub lines: *const crate::command::lines::LineHost,
    pub commandline: *const crate::command::commandline::CommandlineHost,
    pub source_getter_identity: *const c_void,
    pub pair_break: unsafe extern "C" fn(i32, i32) -> bool,
    pub buffers: *const super::buffer::BufferHost,
    pub input: *const InputHost,
    pub arrays: *const ArrayHost,
    pub values: *const ValueHost,
    pub users: *mut GArray,
    pub defaults: *const Digraph,
    pub default_bytes: usize,
    pub headers: *const Header,
    pub enabled: *const i32,
    pub backspaced: *mut i32,
    pub last_character: *mut i32,
    pub result_buffer: *mut u8,
    pub backspace_key: i32,
    pub no_mapping: *mut i32,
    pub allow_keys: *mut i32,
    pub command_stars: *const i32,
    pub message_column: *const i32,
    pub title_highlight: i32,
    pub special_highlight: i32,
    pub two_character_error: *const u8,
    pub one_character_error: *const u8,
    pub list_error: *const u8,
    pub number_error: *const u8,
    pub custom_title: *const u8,
    pub show_command: unsafe extern "C" fn(i32) -> bool,
    pub translate: unsafe extern "C" fn(*const u8) -> *const u8,
    pub mappings: *const super::mapping::MappingHost,
    pub current_buffer: *const *mut c_void,
    pub keymap_state_offset: usize,
    pub keymap_array_offset: usize,
    pub keymap_option_offset: usize,
    pub encoding: *const *mut u8,
    pub compatibility: *mut *mut u8,
    pub source_runtime: unsafe extern "C" fn(*mut u8, i32) -> i32,
    pub current_window: *mut *mut c_void,
    pub window_buffer_offset: usize,
    pub insert_mode_offset: usize,
    pub error_skip: *mut i32,
    pub next_line: unsafe extern "C" fn(*mut c_void) -> *mut u8,
}
impl DigraphHost {
    #[inline]
    pub(crate) unsafe fn cells(&self, character: i32) -> i32 {
        unsafe {
            crate::value::expression::text::reovim_char2cells(
                (*(*self.input).messages).text,
                character,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn put_command(&self, character: i8, shift: bool) {
        unsafe { crate::completion::reovim_putcmdline(character, shift, (*self.mappings).options) }
    }
    #[inline]
    pub(crate) unsafe fn error(&self, text: *const u8) -> bool {
        unsafe {
            let m = (*self.input).messages;
            crate::message::reovim_emsg((self.translate)(text), m)
        }
    }
    #[inline]
    pub(crate) unsafe fn digits(&self, text: *mut *mut u8, strict: bool, default: i32) -> i32 {
        unsafe {
            crate::value::expression::text::reovim_getdigits_int32(
                (*(*self.input).messages).text,
                text,
                strict,
                default,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn advance_message(&self, column: i32) {
        unsafe { crate::message::reovim_msg_advance(column, (*self.input).messages) }
    }
    #[inline]
    pub(crate) unsafe fn composing(&self, character: i32) -> bool {
        unsafe { crate::grapheme::reovim_utf_iscomposing_first(character, self.pair_break) }
    }
    #[inline]
    pub(crate) unsafe fn format_number(&self, out: *mut u8, capacity: usize, number: i32) {
        unsafe {
            let value = Value {
                kind: 1,
                lock: 0,
                data: crate::value::Payload {
                    number: number as i64,
                },
            };
            self.format_value(out, capacity, c" %3d".as_ptr().cast(), value);
        }
    }
    #[inline]
    pub(crate) unsafe fn string_buffer_checked(
        &self,
        value: *const Value,
        buffer: *mut u8,
    ) -> *const u8 {
        unsafe { crate::value::reovim_tv_get_string_buf_chk(self.values, value, buffer) }
    }
    #[inline]
    pub(crate) unsafe fn optional_bool(&self, args: *const Value, index: i32) -> i32 {
        unsafe {
            crate::value::expression::reovim_tv_check_for_opt_bool_arg(
                (*self.mappings).expression_host,
                args,
                index,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn boolean(&self, value: *const Value) -> i64 {
        unsafe { crate::value::reovim_tv_get_number_chk(self.values, value, ptr::null_mut()) }
    }
    #[inline]
    pub(crate) unsafe fn command(&self, text: *const u8) -> i32 {
        // do_cmdline_cmd(): DOCMD_VERBOSE | DOCMD_NOWAIT | DOCMD_KEYTYPED.
        unsafe {
            crate::command::commandline::reovim_do_cmdline(
                text.cast_mut(),
                None,
                ptr::null_mut(),
                0x01 | 0x02 | 0x08,
                self.commandline,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn redraw(&self) {
        unsafe { crate::screen::reovim_status_redraw_curbuf((*(*self.input).messages).screen) }
    }
    #[inline]
    pub(crate) unsafe fn evaluate_string(
        &self,
        source: *mut u8,
        join: bool,
        simple: bool,
    ) -> *mut u8 {
        unsafe {
            crate::value::expression::evaluator::reovim_eval_to_string_eap(
                (*(*self.input).messages).evaluator,
                source,
                join,
                ptr::null_mut(),
                simple,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn format_keymap(
        &self,
        out: *mut u8,
        capacity: usize,
        format: *const u8,
        name: *const u8,
    ) -> i32 {
        unsafe {
            self.format_value(
                out,
                capacity,
                format,
                Value {
                    kind: 2,
                    lock: 0,
                    data: crate::value::Payload {
                        string: name.cast_mut(),
                    },
                },
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn source_getter(&self, command: *mut c_void) -> bool {
        unsafe {
            let e = &*command.cast::<crate::command::ranges::Exarg>();
            crate::command::lines::reovim_cmd_getline_equal(
                e.ea_getline,
                e.cookie,
                self.source_getter_identity,
                self.lines,
            )
        }
    }
    unsafe fn format_value(
        &self,
        out: *mut u8,
        capacity: usize,
        format: *const u8,
        value: Value,
    ) -> i32 {
        unsafe {
            let mut args = [
                value,
                Value {
                    kind: 0,
                    lock: 0,
                    data: crate::value::Payload { number: 0 },
                },
            ];
            crate::format::output::reovim_vsnprintf_typval(
                out,
                capacity,
                format,
                ptr::null_mut(),
                args.as_mut_ptr(),
                (*(*self.input).messages).formatter,
            )
        }
    }
}
#[repr(C)]
pub struct KeymapEntry {
    pub from: *mut u8,
    pub to: *mut u8,
}
macro_rules! export {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Native arguments, tables and callbacks satisfy the original digraph contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$typ,)* host:*const DigraphHost) -> $ret {
            unsafe { let $h = &*host; $body }
        }
    };
}
unsafe fn exact(first: i32, second: i32, meta: bool, h: &DigraphHost) -> i32 {
    unsafe {
        if first < 0 || second < 0 {
            return second;
        }
        // No stored digraph key can match an integer outside the byte range.
        if first > u8::MAX as i32 || second > u8::MAX as i32 {
            return if first == 32 && meta {
                second | 0x80
            } else {
                second
            };
        }
        let key = u16::from_ne_bytes([first as u8, second as u8]);
        let mut result = 0;
        let users = (*h.users).data.cast::<Digraph>();
        for index in 0..(*h.users).len {
            let entry = &*users.add(index as usize);
            if ptr::read_unaligned(ptr::addr_of!(entry.first).cast::<u16>()) == key {
                result = entry.result;
                break;
            }
        }
        if result == 0 {
            let mut entry = h.defaults;
            while (*entry).first != 0 {
                if ptr::read_unaligned(ptr::addr_of!((*entry).first).cast::<u16>()) == key {
                    result = (*entry).result;
                    break;
                }
                entry = entry.add(1);
            }
        }
        if result != 0 {
            result
        } else if first == 32 && meta {
            second | 0x80
        } else {
            second
        }
    }
}
unsafe fn lookup(first: i32, second: i32, meta: bool, h: &DigraphHost) -> i32 {
    unsafe {
        let mut result = exact(first, second, meta, h);
        if result == second && first != second {
            result = exact(second, first, meta, h);
            if result == first {
                result = second;
            }
        }
        result
    }
}
export!(reovim_getexactdigraph,(first:i32,second:i32,meta:bool)->i32,h,{exact(first,second,meta,h)});
export!(reovim_digraph_get,(first:i32,second:i32,meta:bool)->i32,h,{lookup(first,second,meta,h)});
export!(reovim_do_digraph,(character:i32)->i32,h,{
    let mut character = character;
    if character == -1 { *h.backspaced = -1; }
    else if *h.enabled != 0 {
        if *h.backspaced >= 0 { character = lookup(*h.backspaced,character,false,h); }
        *h.backspaced = -1;
        if (character == h.backspace_key || character == 8) && *h.last_character >= 0 {
            *h.backspaced = *h.last_character;
        }
    }
    *h.last_character = character;
    character
});
export!(reovim_get_digraph_for_char,(character:i32)->*mut u8,h,{
    for defaults in [false,true] {
        let mut entry = if defaults { h.defaults } else { (*h.users).data.cast::<Digraph>() };
        let mut index = 0;
        while if defaults { (*entry).first != 0 } else { index < (*h.users).len } {
            if (*entry).result == character {
                *h.result_buffer = (*entry).first;
                *h.result_buffer.add(1) = (*entry).second;
                *h.result_buffer.add(2) = 0;
                return h.result_buffer;
            }
            index += 1;
            entry = entry.add(1);
        }
    }
    ptr::null_mut()
});
unsafe fn read_key(h: &DigraphHost) -> i32 {
    unsafe {
        *h.no_mapping += 1;
        *h.allow_keys += 1;
        let key = super::buffer::reovim_plain_vgetc(h.buffers);
        *h.no_mapping -= 1;
        *h.allow_keys -= 1;
        key
    }
}
export!(reovim_get_digraph,(command_line:bool)->i32,h,{
    let first = read_key(h);
    if first == 27 { return 0; }
    if first < 0 { return first; }
    if command_line {
        if h.cells(first) == 1 && first < 128 && *h.command_stars == 0 {
            h.put_command(first as i8,true);
        }
    } else { (h.show_command)(first); }
    let second = read_key(h);
    if second == 27 { 0 } else { lookup(first,second,true,h) }
});
unsafe fn register(first: i32, second: i32, result: i32, h: &DigraphHost) {
    unsafe {
        let entries = (*h.users).data.cast::<Digraph>();
        for index in 0..(*h.users).len {
            let entry = entries.add(index as usize);
            if (*entry).first as i32 == first && (*entry).second as i32 == second {
                (*entry).result = result;
                return;
            }
        }
        crate::garray::grow(h.arrays, h.users, 1);
        let entry = (*h.users)
            .data
            .cast::<Digraph>()
            .add((*h.users).len as usize);
        *entry = Digraph {
            first: first as u8,
            second: second as u8,
            result,
        };
        (*h.users).len += 1;
    }
}
export!(reovim_registerdigraph,(first:i32,second:i32,result:i32)->(),h,{register(first,second,result,h);});
unsafe fn valid(first: i32, second: i32, h: &DigraphHost) -> bool {
    unsafe {
        if second == 0 {
            let mut message = [0u8; 7];
            let length = crate::unicode::reovim_utf_char2bytes(first, message.as_mut_ptr());
            message[length as usize] = 0;
            (*h.input).argument_error(h.two_character_error, message.as_ptr());
            return false;
        }
        if first == 27 || second == 27 {
            h.error(c"E104: Escape not allowed in digraph".as_ptr().cast());
            return false;
        }
        true
    }
}
export!(reovim_check_digraph_chars_valid,(first:i32,second:i32)->bool,h,{valid(first,second,h)});
export!(reovim_putdigraph,(string:*mut u8)->(),h,{
    let mut string = string;
    while *string != 0 {
        while *string == b' ' || *string == b'\t' { string = string.add(1); }
        if *string == 0 { return; }
        let first = *string;
        let second = *string.add(1);
        string = string.add(2);
        if !valid(first as i32,second as i32,h) { return; }
        while *string == b' ' || *string == b'\t' { string = string.add(1); }
        if !(*string).is_ascii_digit() { h.error(h.number_error);return; }
        let result = h.digits(&mut string,false,-1);
        if result < 0 { h.error(h.number_error);return; }
        register(first as i32,second as i32,result,h);
    }
});
unsafe fn header(text: *const u8, h: &DigraphHost) {
    unsafe {
        if *h.message_column > 0 {
            (*h.input).put_character(10);
        }
        (*h.input).output_translated(text, h.title_highlight, false);
        (*h.input).put_character(10);
    }
}
export!(reovim_digraph_header,(text:*const u8)->(),h,{header(text,h);});
unsafe fn print(entry: *const Digraph, previous: *mut i32, h: &DigraphHost) {
    unsafe {
        if (*entry).result == 0 {
            return;
        }
        if !previous.is_null() {
            let mut section = h.headers;
            while !(*section).text.is_null() {
                if *previous < (*section).start
                    && (*entry).result >= (*section).start
                    && (*entry).result < (*section.add(1)).start
                {
                    header((h.translate)((*section).text), h);
                    break;
                }
                section = section.add(1);
            }
            *previous = (*entry).result;
        }
        if *h.message_column > *(*h.input).columns - 13 {
            (*h.input).put_character(10);
        }
        if *h.message_column % 13 != 0 {
            h.advance_message((*h.message_column / 13 + 1) * 13);
        }
        let mut buffer = [0u8; 30];
        buffer[0] = (*entry).first;
        buffer[1] = (*entry).second;
        buffer[2] = b' ';
        (*h.input).output_translated(buffer.as_ptr(), 0, false);
        let prefix = usize::from(h.composing((*entry).result));
        if prefix != 0 {
            buffer[0] = b' ';
        }
        let count =
            crate::unicode::reovim_utf_char2bytes((*entry).result, buffer.as_mut_ptr().add(prefix))
                as usize;
        buffer[prefix + count] = 0;
        (*h.input).output_translated(buffer.as_ptr(), h.special_highlight, false);
        let prefix = usize::from(h.cells((*entry).result) == 1);
        if prefix != 0 {
            buffer[0] = b' ';
        }
        h.format_number(
            buffer.as_mut_ptr().add(prefix),
            buffer.len() - prefix,
            (*entry).result,
        );
        (*h.input).output_translated(buffer.as_ptr(), 0, false);
    }
}
export!(reovim_printdigraph,(entry:*const Digraph,previous:*mut i32)->(),h,{print(entry,previous,h);});
export!(reovim_listdigraphs,(use_headers:bool)->(),h,{
    let mut previous = 0;
    (*h.input).set_message_kind(c"list_cmd".as_ptr().cast());
    (*h.input).put_character(10);
    let mut entry = h.defaults;
    while (*entry).first != 0 && !*(*h.input).interrupted {
        let mut temporary = *entry;
        temporary.result = exact(temporary.first as i32,temporary.second as i32,false,h);
        if temporary.result != 0 && temporary.result != temporary.second as i32 {
            print(&temporary,if use_headers { &mut previous } else { ptr::null_mut() },h);
        }
        entry = entry.add(1);
        super::os::reovim_fast_breakcheck((*(*h.buffers).reader).os);
    }
    let mut entry = (*h.users).data.cast::<Digraph>();
    let mut index = 0;
    while index < (*h.users).len && !*(*h.input).interrupted {
        if previous >= 0 && use_headers { header((h.translate)(h.custom_title),h); }
        previous = -1;
        print(entry,ptr::null_mut(),h);
        super::os::reovim_fast_breakcheck((*(*h.buffers).reader).os);
        entry = entry.add(1);
        index += 1;
    }
});
unsafe fn append_pair(entry: *const Digraph, list: *mut List, h: &DigraphHost) {
    unsafe {
        let pair = crate::value::reovim_tv_list_alloc(h.values, 2);
        crate::value::reovim_tv_list_append_list(h.values, list, pair);
        let mut buffer = [0u8; 30];
        buffer[0] = (*entry).first;
        buffer[1] = (*entry).second;
        crate::value::reovim_tv_list_append_string(h.values, pair, buffer.as_ptr(), -1);
        let count =
            crate::unicode::reovim_utf_char2bytes((*entry).result, buffer.as_mut_ptr()) as usize;
        buffer[count] = 0;
        crate::value::reovim_tv_list_append_string(h.values, pair, buffer.as_ptr(), -1);
    }
}
export!(reovim_digraph_getlist_appendpair,(entry:*const Digraph,list:*mut List)->(),h,{append_pair(entry,list,h);});
unsafe fn get_list(all: bool, result: *mut Value, h: &DigraphHost) {
    unsafe {
        crate::value::reovim_tv_list_alloc_ret(
            h.values,
            result,
            h.default_bytes as isize + (*h.users).len as isize,
        );
        if all {
            let mut entry = h.defaults;
            while (*entry).first != 0 && !*(*h.input).interrupted {
                let mut temporary = *entry;
                temporary.result = exact(temporary.first as i32, temporary.second as i32, false, h);
                if temporary.result != 0 && temporary.result != temporary.second as i32 {
                    append_pair(&temporary, (*result).data.list, h);
                }
                entry = entry.add(1);
            }
        }
        let mut entry = (*h.users).data.cast::<Digraph>();
        let mut index = 0;
        while index < (*h.users).len && !*(*h.input).interrupted {
            append_pair(entry, (*result).data.list, h);
            entry = entry.add(1);
            index += 1;
        }
    }
}
export!(reovim_digraph_getlist_common,(all:bool,result:*mut Value)->(),h,{get_list(all,result,h);});
unsafe fn characters(
    argument: *const Value,
    first: *mut i32,
    second: *mut i32,
    h: &DigraphHost,
) -> i32 {
    unsafe {
        let mut buffer = [0u8; 65];
        let text = h.string_buffer_checked(argument, buffer.as_mut_ptr());
        let mut cursor = text;
        if !cursor.is_null() && *cursor != 0 {
            *first = crate::text_unicode::reovim_text_char_adv(&mut cursor);
            if *cursor != 0 {
                *second = crate::text_unicode::reovim_text_char_adv(&mut cursor);
                if *cursor == 0 {
                    return i32::from(valid(*first, *second, h));
                }
            }
        }
        (*h.input).argument_error(h.two_character_error, text);
        0
    }
}
export!(reovim_get_digraph_chars,(argument:*const Value,first:*mut i32,second:*mut i32)->i32,h,{characters(argument,first,second,h)});
unsafe fn set(chars: *const Value, digraph: *const Value, h: &DigraphHost) -> bool {
    unsafe {
        let mut first = 0;
        let mut second = 0;
        if characters(chars, &mut first, &mut second, h) == 0 {
            return false;
        }
        let mut buffer = [0u8; 65];
        let text = h.string_buffer_checked(digraph, buffer.as_mut_ptr());
        if text.is_null() {
            return false;
        }
        let mut cursor = text;
        let result = crate::text_unicode::reovim_text_char_adv(&mut cursor);
        if *cursor != 0 {
            (*h.input).argument_error(h.one_character_error, text);
            return false;
        }
        register(first, second, result, h);
        true
    }
}
export!(reovim_digraph_set_common,(chars:*const Value,digraph:*const Value)->bool,h,{set(chars,digraph,h)});
export!(reovim_f_digraph_get,(arguments:*mut Value,result:*mut Value,_data:HistoryFunctionData)->(),h,{
    (*result).kind = 2;
    (*result).data.string = ptr::null_mut();
    let text = (*h.input).value_string_checked(arguments);
    if text.is_null() { return; }
    if CStr::from_ptr(text.cast()).to_bytes().len() != 2 {
        (*h.input).argument_error(h.two_character_error,text);return;
    }
    let code = lookup(*text as i8 as i32,*text.add(1) as i8 as i32,false,h);
    let mut buffer = [0u8;65];
    let count = crate::unicode::reovim_utf_char2bytes(code,buffer.as_mut_ptr()) as usize;
    buffer[count] = 0;
    (*result).data.string = (*h.input).save_string(buffer.as_ptr(),CStr::from_ptr(buffer.as_ptr().cast()).to_bytes().len());
});
export!(reovim_f_digraph_getlist,(arguments:*mut Value,result:*mut Value,_data:HistoryFunctionData)->(),h,{
    if h.optional_bool(arguments,0)==0 { return; }
    let all = (*arguments).kind != 0 && h.boolean(arguments)!=0;
    get_list(all,result,h);
});
export!(reovim_f_digraph_set,(arguments:*mut Value,result:*mut Value,_data:HistoryFunctionData)->(),h,{
    (*result).kind = 7;
    (*result).data.small = i32::from(set(arguments,arguments.add(1),h));
});
export!(reovim_f_digraph_setlist,(arguments:*mut Value,result:*mut Value,_data:HistoryFunctionData)->(),h,{
    (*result).kind = 7;
    (*result).data.small = 0;
    if (*arguments).kind != 4 { h.error(h.list_error);return; }
    let list = (*arguments).data.list;
    if list.is_null() { (*result).data.small = 1;return; }
    let mut item = (*list).first;
    while !item.is_null() {
        if (*item).value.kind != 4 { h.error(h.list_error);return; }
        let pair = (*item).value.data.list;
        if pair.is_null() || (*pair).len != 2 { h.error(h.list_error);return; }
        let first = (*pair).first;
        if !set(&(*first).value,&(*(*first).next).value,h) { return; }
        item = (*item).next;
    }
    (*result).data.small = 1;
});

unsafe fn keymap_field<T>(h: &DigraphHost, offset: usize) -> *mut T {
    unsafe { (*h.current_buffer).cast::<u8>().add(offset).cast() }
}
unsafe fn copy_parts(output: *mut u8, capacity: usize, parts: &[&[u8]]) {
    unsafe {
        let mut length = 0;
        for part in parts {
            let used = part
                .len()
                .min(capacity.saturating_sub(1).saturating_sub(length));
            ptr::copy_nonoverlapping(part.as_ptr(), output.add(length), used);
            length += used;
        }
        if capacity != 0 {
            *output.add(length) = 0;
        }
    }
}
export!(reovim_keymap_ga_clear,(array:*mut GArray)->(),h,{
    let entries=(*array).data.cast::<KeymapEntry>();
    for index in 0..(*array).len as usize {
        (*h.input).free((*entries.add(index)).from.cast());
        (*h.input).free((*entries.add(index)).to.cast());
    }
});
export!(reovim_keymap_unload,()->(),h,{
    if *keymap_field::<i32>(h,h.keymap_state_offset) & 2==0 {return;}
    let saved= *h.compatibility;*h.compatibility=c"C".as_ptr().cast_mut().cast();
    let array=keymap_field::<GArray>(h,h.keymap_array_offset);
    let entries=(*array).data.cast::<KeymapEntry>();
    let mut command=[0u8;30];
    let mut index=0usize;
    while index<(*keymap_field::<GArray>(h,h.keymap_array_offset)).len as usize {
        copy_parts(command.as_mut_ptr(),command.len(),&[b"<buffer> ",CStr::from_ptr((*entries.add(index)).from.cast()).to_bytes()]);
        super::mapping::reovim_do_map(1,command.as_mut_ptr(),32,false,h.mappings);index+=1;
    }
    reovim_keymap_ga_clear(keymap_field(h,h.keymap_array_offset),h);
    *h.compatibility=saved;
    crate::garray::clear(h.arrays,keymap_field(h,h.keymap_array_offset));
    *keymap_field::<i32>(h,h.keymap_state_offset) &= !2;
    h.redraw();
});
export!(reovim_keymap_init,()->*mut u8,h,{
    *keymap_field::<i32>(h,h.keymap_state_offset) &= !1;
    let name= *keymap_field::<*mut u8>(h,h.keymap_option_offset);
    if *name==0 {
        reovim_keymap_unload(h);h.command(c"unlet! b:keymap_name".as_ptr().cast());
    } else {
        let name=CStr::from_ptr(name.cast()).to_bytes();
        let encoding=CStr::from_ptr((*h.encoding).cast()).to_bytes();
        let capacity=name.len()+encoding.len()+14;
        let file=(*h.input).allocate(capacity).cast::<u8>();
        copy_parts(file,capacity,&[b"keymap/",name,b"_",encoding,b".vim"]);
        if (h.source_runtime)(file,0)==0 {
            let name= *keymap_field::<*mut u8>(h,h.keymap_option_offset);
            copy_parts(file,capacity,&[b"keymap/",CStr::from_ptr(name.cast()).to_bytes(),b".vim"]);
            if (h.source_runtime)(file,0)==0 {
                (*h.input).free(file.cast());return c"E544: Keymap file not found".as_ptr().cast_mut().cast();
            }
        }
        (*h.input).free(file.cast());
    }
    ptr::null_mut()
});

export!(reovim_ex_loadkeymap,(command:*mut c_void)->(),h,{
    if !h.source_getter(command) {h.error(c"E105: Using :loadkeymap not in a sourced file".as_ptr().cast());return;}
    let saved= *h.compatibility;
    reovim_keymap_unload(h);
    *keymap_field::<i32>(h,h.keymap_state_offset)=0;
    let array=keymap_field::<GArray>(h,h.keymap_array_offset);
    array.write(GArray {len:0,maxlen:0,itemsize:core::mem::size_of::<KeymapEntry>() as i32,growsize:20,data:ptr::null_mut()});
    *h.compatibility=c"C".as_ptr().cast_mut().cast();
    loop {
        let line=(h.next_line)(command);if line.is_null() {break;}
        let mut cursor=line;
        while matches!(*cursor,b' '|b'\t') {cursor=cursor.add(1);}
        if *cursor!=b'"' && *cursor!=0 {
            let array=keymap_field::<GArray>(h,h.keymap_array_offset);
            crate::garray::grow(h.arrays,array,1);
            let entry=(*array).data.cast::<KeymapEntry>().add((*array).len as usize);(*array).len+=1;
            let mut end=cursor;while *end!=0 && !matches!(*end,b' '|b'\t') {end=end.add(1);}
            (*entry).from=(*h.input).save_string(cursor,end.offset_from(cursor) as usize);
            cursor=end;while matches!(*cursor,b' '|b'\t') {cursor=cursor.add(1);}
            end=cursor;while *end!=0 && !matches!(*end,b' '|b'\t') {end=end.add(1);}
            (*entry).to=(*h.input).save_string(cursor,end.offset_from(cursor) as usize);
            if CStr::from_ptr((*entry).from.cast()).count_bytes()+CStr::from_ptr((*entry).to.cast()).count_bytes()>=200
                || *(*entry).from==0 || *(*entry).to==0 {
                if *(*entry).to==0 {h.error(c"E791: Empty keymap entry".as_ptr().cast());}
                (*h.input).free((*entry).from.cast());(*h.input).free((*entry).to.cast());
                (*keymap_field::<GArray>(h,h.keymap_array_offset)).len-=1;
            }
        }
        (*h.input).free(line.cast());
    }
    let mut index=0;let mut buffer=[0u8;211];
    while index<(*keymap_field::<GArray>(h,h.keymap_array_offset)).len {
        let entry=(*keymap_field::<GArray>(h,h.keymap_array_offset)).data.cast::<KeymapEntry>().add(index as usize);
        copy_parts(buffer.as_mut_ptr(),buffer.len(),&[b"<buffer> ",CStr::from_ptr((*entry).from.cast()).to_bytes(),b" ",CStr::from_ptr((*entry).to.cast()).to_bytes()]);
        super::mapping::reovim_do_map(0,buffer.as_mut_ptr(),32,false,h.mappings);index+=1;
    }
    *h.compatibility=saved;
    *keymap_field::<i32>(h,h.keymap_state_offset)|=2;
    h.redraw();
});
export!(reovim_get_keymap_str,(window:*mut c_void,format:*mut u8,output:*mut u8,length:i32)->i32,h,{
    let buffer= *window.cast::<u8>().add(h.window_buffer_offset).cast::<*mut c_void>();
    if *buffer.cast::<u8>().add(h.insert_mode_offset).cast::<i64>() !=1 {return 0;}
    let old_buffer= *h.current_buffer;let old_window= *h.current_window;
    *h.current_buffer.cast_mut()=buffer;*h.current_window=window;
    *h.error_skip+=1;
    let mut expression= *b"b:keymap_name\0";
    let evaluated=h.evaluate_string(expression.as_mut_ptr(),false,false);
    *h.error_skip-=1;
    *h.current_buffer.cast_mut()=old_buffer;*h.current_window=old_window;
    let mut name=evaluated;
    if name.is_null() || *name==0 {
        let buffer= *window.cast::<u8>().add(h.window_buffer_offset).cast::<*mut c_void>();
        name=if *buffer.cast::<u8>().add(h.keymap_state_offset).cast::<i32>() & 2!=0 {
            *buffer.cast::<u8>().add(h.keymap_option_offset).cast::<*mut u8>()
        } else {c"lang".as_ptr().cast_mut().cast()};
    }
    let mut written=h.format_keymap(output,length as usize,format,name);
    (*h.input).free(evaluated.cast());
    if written<0 || written>length-1 {*output=0;written=0;}
    written
});
