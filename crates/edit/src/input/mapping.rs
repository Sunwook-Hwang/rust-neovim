//! Mapping lookup, mode clearing and language maps operate on native tables.
use crate::decoration::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair, ApiString};
use crate::garray::GArray;
use crate::script::{self, Object, ScriptEngine, steel_keymap_ref, steel_keymap_slot};
use crate::value::{Payload, Value};
use core::ffi::{CStr, c_void};
use core::ptr;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MappingScriptContext {
    pub id: i32,
    pub sequence: i32,
    pub line: i32,
    pub channel: u64,
}
#[repr(C)]
pub struct MapBlock {
    pub next: *mut MapBlock,
    pub alternate: *mut MapBlock,
    pub keys: *mut u8,
    pub text: *mut u8,
    pub original: *mut u8,
    pub lua_reference: i32,
    pub key_length: i32,
    pub mode: i32,
    pub simplified: i32,
    pub noremap: i32,
    pub silent: i8,
    pub nowait: i8,
    pub expression: i8,
    pub script: MappingScriptContext,
    pub description: *mut u8,
    pub replace_keycodes: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LanguageEntry {
    pub from: i32,
    pub to: i32,
}
#[repr(C)]
pub struct MapArguments {
    pub buffer: bool,
    pub expression: bool,
    pub noremap: bool,
    pub nowait: bool,
    pub script: bool,
    pub silent: bool,
    pub unique: bool,
    pub replace_keycodes: bool,
    pub lhs: [u8; 51],
    pub lhs_length: usize,
    pub alternate_lhs: [u8; 51],
    pub alternate_length: usize,
    pub rhs: *mut u8,
    pub rhs_length: usize,
    pub lua_reference: i32,
    pub noop: bool,
    pub original_rhs: *mut u8,
    pub original_length: usize,
    pub description: *mut u8,
}
#[repr(C)]
pub struct KeymapOptions {
    pub present: u64,
    pub noremap: bool,
    pub nowait: bool,
    pub silent: bool,
    pub script: bool,
    pub expression: bool,
    pub unique: bool,
    pub callback: i32,
    pub description: ApiString,
    pub replace_keycodes: bool,
}
pub(crate) const BUFFER_CONTROL_C: usize = 12496;
pub(crate) const EXPANSION_CONTEXT_OFFSET: usize = 8;
pub(crate) const EXPANSION_PATTERN_OFFSET: usize = 0;
pub(crate) const COMMAND_MAP: i32 = 275;
pub(crate) const COMMAND_UNMAP: i32 = 500;
pub(crate) const EXPANSION_NOTHING: i32 = 0;
pub(crate) const EXPANSION_MAPPINGS: i32 = 16;
pub(crate) const SPECIAL_HIGHLIGHT: i32 = 1;
pub(crate) const BUFFER_MAPS: usize = 5624;
pub(crate) const BUFFER_ABBREVIATION: usize = 7672;
pub(crate) const BUFFER_HANDLE: usize = 0;
pub(crate) const FUNCTION_FLAGS: usize = 4;
pub(crate) const FUNCTION_LUA: usize = 96;
#[repr(C)]
pub struct MappingHost(pub u8);
use crate::ffi::libc_ext::{fputc, fputs, strncmp, strstr};
fn string_value(text: *const u8) -> Value {
    Value {
        kind: 2,
        lock: 0,
        data: Payload {
            string: text.cast_mut(),
        },
    }
}
fn number_value(number: i64) -> Value {
    Value {
        kind: 1,
        lock: 0,
        data: Payload { number },
    }
}
fn end_value() -> Value {
    Value {
        kind: 0,
        lock: 0,
        data: Payload { number: 0 },
    }
}
impl MappingHost {
    #[inline]
    pub(crate) unsafe fn dict_to_value(&self, dict: ApiDict, result: *mut Value) {
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_mapping_dict_to_value(dict, result)
        }
    }
    #[inline]
    pub(crate) unsafe fn free_object(&self, value: ApiObject) {
        unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_object(value) }
    }
    #[inline]
    pub(crate) unsafe fn find_buffer(
        &self,
        handle: i32,
        error: *mut crate::decoration::ApiError,
    ) -> *mut c_void {
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_mapping_find_buffer(
                handle, error,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn set_script(&self, channel: u64) -> MappingScriptContext {
        unsafe {
            core::mem::transmute(
                crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_set_sctx(channel),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn api_error(
        &self,
        error: *mut crate::decoration::ApiError,
        validation: bool,
        message: *const u8,
        argument: *const u8,
    ) {
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_mapping_api_error(
                error, validation, message, argument,
            )
        }
    }
    #[inline]
    unsafe fn clear_lua(&self, reference: *mut i32) {
        unsafe {
            if *reference != -2 {
                self.free_lua(*reference);
                *reference = -2;
            }
        }
    }

    #[inline]
    unsafe fn word_character(&self, text: *const u8) -> bool {
        unsafe {
            crate::value::expression::text::reovim_vim_iswordp_buf(
                (&raw const crate::value::expression::text::retired::reovim_text_host),
                text,
                *self.current_buffer(),
            )
        }
    }
    #[inline]
    unsafe fn last_set(&self, context: MappingScriptContext) {
        unsafe {
            crate::value::expression::evaluator::message::reovim_message_last_set(
                self.evaluation_messages(),
                ptr::read(
                    (&context as *const MappingScriptContext)
                        .cast::<crate::value::expression::evaluator::parser::ScriptContext>(),
                ),
            )
        }
    }
    #[inline]
    unsafe fn put_end_of_line(&self, file: *mut c_void) -> i32 {
        unsafe { crate::ex_session::reovim_put_eol(file) }
    }
    #[inline]
    unsafe fn illegal_mode(&self) {
        unsafe {
            crate::message::reovim_iemsg(
                self.translate(c"E228: makemap: Illegal mode".as_ptr().cast()),
                crate::input::input_hf::messages(),
            )
        }
    }
    #[inline]
    unsafe fn missing_mapping(&self, abbreviation: bool) {
        unsafe {
            crate::message::reovim_msg(
                self.translate(
                    if abbreviation {
                        c"No abbreviation found"
                    } else {
                        c"No mapping found"
                    }
                    .as_ptr()
                    .cast(),
                ),
                0,
                crate::input::input_hf::messages(),
            );
        }
    }
    #[inline]
    unsafe fn exists_error(&self, code: i32, abbreviation: bool, text: *const u8) {
        unsafe {
            crate::message::typed_error(
                self.api_exists_errors()[(code - 5) as usize * 2 + usize::from(abbreviation)],
                text,
                false,
                &*crate::input::input_hf::messages(),
            )
        }
    }
    #[inline]
    unsafe fn dictionary_string(
        &self,
        dictionary: *const crate::value::Dict,
        key: *const u8,
        save: bool,
    ) -> *mut u8 {
        unsafe {
            crate::value::reovim_tv_dict_get_string(
                &raw const crate::value::typval_retired::reovim_value_host,
                dictionary,
                key,
                save,
                self.dictionary_number_buffer(),
            )
        }
    }
    #[inline]
    unsafe fn find_function(&self, name: *const u8) -> *mut c_void {
        unsafe {
            crate::value::expression::evaluator::userfunc::reovim_user_find_func(
                crate::value::expression::evaluator::vars::retired::reovim_var_runtime_host.user(),
                name,
            )
            .cast()
        }
    }
    #[inline]
    unsafe fn illegal_map_mode(&self, mode: *const u8) {
        unsafe {
            crate::message::typed_error(
                self.illegal_mode_format(),
                mode,
                false,
                &*crate::input::input_hf::messages(),
            )
        }
    }
    #[inline]
    unsafe fn set_character(&self, character: i32) {
        unsafe {
            crate::value::expression::evaluator::vars::reovim_vars_set_char(
                character,
                (&raw const crate::value::expression::evaluator::vars::retired::reovim_var_runtime_host),
            )
        }
    }
    unsafe fn translate(&self, text: *const u8) -> *const u8 {
        crate::input::prompt::prompt_hf::translate(text)
    }
    unsafe fn format(
        &self,
        output: *mut u8,
        capacity: usize,
        format: *const u8,
        args: &mut [Value],
    ) {
        unsafe {
            crate::format::output::reovim_vsnprintf_typval(
                output,
                capacity,
                format,
                ptr::null_mut(),
                args.as_mut_ptr(),
            );
        }
    }
    unsafe fn missing_character(&self, output: *mut u8, capacity: usize, character: i32) {
        unsafe {
            let m = &*crate::input::input_hf::messages();
            let t = &crate::value::expression::text::retired::reovim_text_host;
            let decoded = if character < 0 {
                (-character) & 255
            } else {
                character
            };
            let buffer = *self.current_buffer();
            let translated = crate::text::reovim_text_translate(
                character,
                t.translate_buf(),
                t.chartab(),
                *t.initialized(),
                !buffer.is_null()
                    && decoded == 13
                    && crate::options::reovim_get_fileformat(buffer, self.options()) == 2,
                *m.display_flags() & m.uhex_mask() != 0,
            );
            let mut args = [string_value(translated), end_value()];
            self.format(
                output,
                capacity,
                self.translate(
                    c"E357: 'langmap': Matching character missing for %s"
                        .as_ptr()
                        .cast(),
                ),
                &mut args,
            );
        }
    }
    unsafe fn extra_characters(&self, output: *mut u8, capacity: usize, text: *const u8) {
        unsafe {
            let mut args = [string_value(text), end_value()];
            self.format(
                output,
                capacity,
                self.translate(
                    c"E358: 'langmap': Extra characters after semicolon: %s"
                        .as_ptr()
                        .cast(),
                ),
                &mut args,
            );
        }
    }
    unsafe fn warn_mapping(
        &self,
        from: *const u8,
        from_length: i32,
        to: *const u8,
        to_length: i32,
    ) {
        unsafe {
            let m = &*crate::input::input_hf::messages();
            let mut args = [
                number_value(i64::from(from_length)),
                string_value(from),
                number_value(i64::from(to_length)),
                string_value(to),
                end_value(),
            ];
            self.format(
                m.io_buffer(),
                crate::input::IO_CAPACITY,
                c"'langmap': Mapping from %.*s to %.*s will not work properly"
                    .as_ptr()
                    .cast(),
                &mut args,
            );
            crate::message::reovim_swmsg(true, m);
        }
    }
    pub(crate) unsafe fn report_lua_error(&self, text: *const u8) {
        unsafe {
            let m = &*crate::input::input_hf::messages();
            if crate::message::reovim_emsg_not_now(m) != 0 {
                return;
            }
            let mut args = [string_value(text), end_value()];
            self.format(
                m.multiline_buffer(),
                m.multiline_capacity(),
                c"E5108: %s".as_ptr().cast(),
                &mut args,
            );
            crate::message::reovim_semsg_multiline(c"emsg".as_ptr().cast(), m);
        }
    }

    #[inline]
    unsafe fn lua_script(&self, context: *mut MappingScriptContext) {
        unsafe {
            crate::upcalls::reovim_lua_set_sctx(context.cast(), crate::host_tables::lua_runtime())
        }
    }
    #[inline]
    unsafe fn lua_description(&self, reference: i32, arena: *mut c_void) -> *mut u8 {
        // SAFETY: the caller supplies a live arena or null for an owned string.
        unsafe {
            if let Some(id) = steel_keymap_ref(reference) {
                let label = ScriptEngine::Steel.label(id);
                return crate::allocation::reovim_arena_memdupz(
                    arena.cast(),
                    label.as_ptr().cast(),
                    label.len(),
                    crate::allocation::host(),
                );
            }
            crate::upcalls::reovim_lua_funcref_str(
                reference,
                arena.cast(),
                crate::host_tables::lua_runtime(),
            )
        }
    }
    #[inline]
    unsafe fn retain_lua(&self, reference: i32) -> i32 {
        unsafe { crate::upcalls::reovim_lua_copy_ref(reference, crate::host_tables::lua_runtime()) }
    }
    #[inline]
    unsafe fn free_lua(&self, reference: i32) {
        if let Some(id) = steel_keymap_ref(reference) {
            script::free_ref(ScriptEngine::Steel, id);
            return;
        }
        // SAFETY: caller passes a valid Lua registry reference owned by this mapping.
        unsafe { crate::upcalls::reovim_lua_free_ref(reference, crate::host_tables::lua_runtime()) }
    }
    #[inline]
    unsafe fn call_lua(
        &self,
        reference: i32,
        error: *mut crate::decoration::ApiError,
    ) -> ApiObject {
        unsafe {
            crate::upcalls::reovim_lua_call_ref(
                reference,
                ptr::null(),
                ApiArray {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                },
                0,
                ptr::null_mut(),
                error,
                crate::host_tables::lua_runtime(),
            )
        }
    }
    #[inline]
    unsafe fn boolean(&self, value: *const Value) -> i64 {
        unsafe {
            crate::value::control::reovim_value_bool(
                (*crate::input::input_hf::messages()).value_control(),
                value,
            )
        }
    }
    #[inline]
    unsafe fn clear_error(&self, error: *mut crate::decoration::ApiError) {
        unsafe {
            crate::decoration::clear_api_error(
                error,
                (*crate::input::input_hf::messages()).allocation(),
            )
        }
    }
    #[inline]
    unsafe fn eval_string(&self, source: *mut u8, join: bool, simple: bool) -> *mut u8 {
        unsafe {
            crate::value::expression::evaluator::reovim_eval_to_string_eap(
                &raw const crate::value::expression::evaluator::reovim_evaluator_host,
                source,
                join,
                ptr::null_mut(),
                simple,
            )
        }
    }

    #[inline]
    unsafe fn message_kind(&self, text: *const u8) {
        unsafe { crate::message::reovim_msg_ext_set_kind(text, crate::input::input_hf::messages()) }
    }
    #[inline]
    unsafe fn message_start(&self) {
        unsafe { crate::message::reovim_msg_start(crate::input::input_hf::messages()) }
    }
    #[inline]
    unsafe fn filter_message(&self, text: *const u8) -> bool {
        unsafe { crate::message::reovim_message_filtered(text, crate::input::input_hf::messages()) }
    }
    #[inline]
    unsafe fn put_character(&self, code: i32) {
        unsafe { crate::message::reovim_msg_putchar(code, crate::input::input_hf::messages()) }
    }
    #[inline]
    unsafe fn put_string(&self, text: *const u8) {
        unsafe { crate::message::reovim_msg_puts(text, crate::input::input_hf::messages()) }
    }
    #[inline]
    unsafe fn put_highlight(&self, text: *const u8, highlight: i32, history: bool) {
        unsafe {
            crate::message::reovim_msg_puts_hl(
                text,
                highlight,
                history,
                crate::input::input_hf::messages(),
            )
        }
    }
    #[inline]
    unsafe fn put_special(&self, text: *const u8, spaces: bool, maximum: i32) -> i32 {
        unsafe {
            crate::message::reovim_msg_outtrans_special(
                text,
                spaces,
                maximum,
                crate::input::input_hf::messages(),
            )
        }
    }
    #[inline]
    unsafe fn clear_message(&self) {
        unsafe { crate::message::reovim_msg_clr_eos(crate::input::input_hf::messages()) }
    }
    #[inline]
    unsafe fn special_save(&self, text: *const u8, spaces: bool, less: bool) -> *mut u8 {
        unsafe {
            crate::message::reovim_str2special_save(
                text,
                spaces,
                less,
                crate::input::input_hf::messages(),
            )
        }
    }
    #[inline]
    unsafe fn special_arena(
        &self,
        text: *const u8,
        spaces: bool,
        less: bool,
        arena: *mut crate::script::api_object::UiArena,
    ) -> *mut u8 {
        unsafe {
            crate::message::reovim_str2special_arena(
                text,
                spaces,
                less,
                arena.cast(),
                crate::input::input_hf::messages(),
            )
        }
    }
}

macro_rules! export {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Native mapping tables and arguments satisfy the original mapping contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$typ,)* host:*const MappingHost) -> $ret {
            unsafe { let $h = &*host; $body }
        }
    };
}
export!(reovim_map_to_exists,(text:*const u8,modes:*const u8,abbreviation:bool)->bool,h,{
    let mut allocation=ptr::null_mut();
    let right=crate::keycodes::reovim_replace_termcodes(text,CStr::from_ptr(text.cast()).count_bytes(),&mut allocation,0,2,ptr::null_mut(),*h.compatibility(),h.keys());
    let mut mode=0;
    for byte in CStr::from_ptr(modes.cast()).to_bytes() {
        mode|=match byte { b'n'=>1,b'v'=>66,b'x'=>2,b's'=>64,b'o'=>4,b'i'=>16,b'l'=>32,b'c'=>8,_=>0 };
    }
    let result=reovim_map_to_exists_mode(right,mode,abbreviation,h);
    (*h.input()).free(allocation.cast());
    result
});
export!(reovim_translate_mapping,(text:*const u8,compatibility:*const u8)->*mut u8,h,{
    let mut array=GArray {len:0,maxlen:0,itemsize:1,growsize:40,data:ptr::null_mut()};
    let backslash=CStr::from_ptr(compatibility.cast()).to_bytes().contains(&b'B');
    let mut cursor=text;
    while *cursor!=0 {
        let mut character= *cursor as i32;
        if character==128 && *cursor.add(1)!=0 && *cursor.add(2)!=0 {
            let mut modifiers=0;
            if *cursor.add(1)==252 {
                modifiers= *cursor.add(2) as i32;
                cursor=cursor.add(3);character= *cursor as i32;
            }
            if character==128 && *cursor.add(1)!=0 && *cursor.add(2)!=0 {
                character=match *cursor.add(1) {
                    254=>128,255=>0,
                    second=>-(second as i32+((*cursor.add(2) as i32)<<8)),
                };
                cursor=cursor.add(2);
            }
            if character<0 || modifiers!=0 {
                let name=crate::keycodes::reovim_get_special_key_name(character,modifiers,h.keys());
                crate::garray::reovim_ga_concat(h.arrays(),&mut array,name);
                cursor=cursor.add(1);continue;
            }
        }
        if matches!(character,32|9|10|22|60) || (character==92 && !backslash) {
            crate::garray::reovim_ga_append(h.arrays(),&mut array,if backslash {22} else {92});
        }
        if character!=0 { crate::garray::reovim_ga_append(h.arrays(),&mut array,character as u8); }
        cursor=cursor.add(1);
    }
    crate::garray::reovim_ga_append(h.arrays(),&mut array,0);
    array.data
});

fn hash(mode: i32, first: i32) -> usize {
    if mode & (1 | 2 | 64 | 4 | 128) != 0 {
        first as usize
    } else {
        (first ^ 128) as usize
    }
}
export!(reovim_showmap,(entry:*mut MapBlock,local:bool)->(),h,{
    if h.filter_message((*entry).keys) && h.filter_message((*entry).text)
        && ((*entry).description.is_null() || h.filter_message((*entry).description)) {return;}
    if *h.message_column()>0 || *h.message_silent()!=0 {
        h.put_character(10);if *crate::input::input_hf::interrupted() {return;}
    }
    let mut modes=[0u8;7];reovim_map_mode_to_chars((*entry).mode,modes.as_mut_ptr(),h);
    h.put_string(modes.as_ptr());
    let mut length=CStr::from_ptr(modes.as_ptr().cast()).count_bytes();
    loop {length+=1;if length>3 {break;}h.put_character(32);}
    length=h.put_special((*entry).keys,true,0) as usize;
    loop {h.put_character(32);length+=1;if length>=12 {break;}}
    match (*entry).noremap {
        -1=>h.put_highlight(c"*".as_ptr().cast(),SPECIAL_HIGHLIGHT,false),
        -2=>h.put_highlight(c"&".as_ptr().cast(),SPECIAL_HIGHLIGHT,false),
        _=>h.put_character(32),
    }
    h.put_character(if local {64} else {32});
    if (*entry).lua_reference != -2 {
        let description=h.lua_description((*entry).lua_reference,ptr::null_mut());
        h.put_highlight(description,SPECIAL_HIGHLIGHT,false);
        (*h.input()).free(description.cast());
    } else if *(*entry).text==0 {h.put_highlight(c"<Nop>".as_ptr().cast(),SPECIAL_HIGHLIGHT,false);}
    else {h.put_special((*entry).text,false,0);}
    if !(*entry).description.is_null() {
        h.put_string(c"\n                 ".as_ptr().cast());h.put_string((*entry).description);
    }
    if *h.verbose()>0 {h.last_set((*entry).script);}
    h.clear_message();
});
export!(reovim_buf_do_map,(maptype:i32,args:*mut MapArguments,mode:i32,abbreviation:bool,buffer:*mut c_void)->i32,h,{
    let mut maptype=maptype;
    let maps=if (*args).buffer {buffer.cast::<u8>().add(BUFFER_MAPS).cast::<*mut MapBlock>()} else {h.global_maps()};
    let abbreviations=if (*args).buffer {buffer.cast::<u8>().add(BUFFER_ABBREVIATION).cast()} else {h.global_abbreviation()};
    let buffer_maps=buffer.cast::<u8>().add(BUFFER_MAPS).cast::<*mut MapBlock>();
    let mut results=[ptr::null_mut::<MapBlock>();2];
    let mut result=0;
    let lhs_only=maptype==3;if lhs_only {maptype=1;}
    let noremap=if (*args).script {-2} else if maptype==2 {-1} else {0};
    let has_lhs=(*args).lhs[0]!=0;
    let has_rhs=(*args).lua_reference != -2 || *(*args).rhs!=0 || (*args).noop;
    let print= !has_lhs || (maptype!=1 && !has_rhs);
    if print {h.message_kind(c"list_cmd".as_ptr().cast());}
    let simplified=(*args).alternate_length!=0;
    'finish: {
        if maptype==1 && !has_lhs {result=1;break 'finish;}
        for (key_round,result_slot) in results.iter_mut().enumerate() {
            if key_round==1 && !simplified {break;}
            let round_simplified=key_round==0 && simplified;
            let (lhs,length)=if key_round==1 || (simplified && print) {
                (ptr::addr_of!((*args).alternate_lhs).cast::<u8>(),(*args).alternate_length as i32)
            } else {(ptr::addr_of!((*args).lhs).cast::<u8>(),(*args).lhs_length as i32)};
            let mut did_it=false;let mut did_local=false;
            if has_lhs {
                if length>50 {result=1;break 'finish;}
                if abbreviation && maptype!=1 {
                    let first=h.word_character(lhs);let mut last=first;let mut same= -1;let mut count=1;
                    let mut cursor=advance_cluster(lhs.cast_mut(),h).cast_const();
                    while cursor<lhs.add(length as usize) {
                        count+=1;last=h.word_character(cursor);
                        if same== -1 && last!=first {same=count-1;}
                        cursor=advance_cluster(cursor.cast_mut(),h).cast_const();
                    }
                    if (last && count>2 && same>=0 && same<count-1)
                        || core::slice::from_raw_parts(lhs,length as usize).iter().any(|byte|matches!(byte,b' '|b'\t')) {
                        result=1;break 'finish;
                    }
                }
            }
            if has_lhs && has_rhs && abbreviation {*h.no_abbreviation()=false;}
            if print {h.message_start();}
            if (*args).unique && maps==buffer_maps && has_lhs && has_rhs && maptype!=1 {
                for index in 0..if abbreviation {1} else {256} {
                    if *crate::input::input_hf::interrupted() {break;}
                    let mut entry=if abbreviation {*h.global_abbreviation()} else {*h.global_maps().add(index)};
                    while !entry.is_null() && !*crate::input::input_hf::interrupted() {
                        if (*entry).mode & mode!=0 && (*entry).key_length==length && same_prefix((*entry).keys,lhs,length) {
                            result=6;break 'finish;
                        }
                        entry=(*entry).next;
                    }
                }
            }
            if maps!=buffer_maps && !has_rhs && maptype!=1 {
                for index in 0..if abbreviation {1} else {256} {
                    if *crate::input::input_hf::interrupted() {break;}
                    let mut entry= *head(buffer,true,abbreviation,index,h);
                    while !entry.is_null() && !*crate::input::input_hf::interrupted() {
                        if (*entry).simplified==0 && (*entry).mode & mode!=0
                            && (!has_lhs || same_prefix((*entry).keys,lhs,(*entry).key_length.min(length))) {
                            reovim_showmap(entry,true,h);did_local=true;
                        }
                        entry=(*entry).next;
                    }
                }
            }
            for round in 0..if maptype==1 && !lhs_only {2} else {1} {
                if did_it || *crate::input::input_hf::interrupted() {break;}
                let (start,end)=if (round==0 && has_lhs) || abbreviation {
                    let start=if abbreviation {0} else {hash(mode,*lhs as i32)};(start,start+1)
                } else {(0,256)};
                for index in start..end {
                    if *crate::input::input_hf::interrupted() {break;}
                    let mut link=if abbreviation {abbreviations} else {maps.add(index)};
                    while !(*link).is_null() && !*crate::input::input_hf::interrupted() {
                        let entry= *link;
                        if (*entry).mode & mode==0 {link=ptr::addr_of_mut!((*entry).next);continue;}
                        if !has_lhs {
                            if (*entry).simplified==0 {reovim_showmap(entry,maps!=h.global_maps(),h);did_it=true;}
                        } else {
                            let (source,n)=if round!=0 {((*entry).text,CStr::from_ptr((*entry).text.cast()).count_bytes() as i32)}
                                else {((*entry).keys,(*entry).key_length)};
                            if same_prefix(source,lhs,n.min(length)) {
                                if maptype==1 {
                                    if n!=length && (!abbreviation || round!=0 || n>length || !only_white(lhs.add(n as usize))) {
                                        link=ptr::addr_of_mut!((*entry).next);continue;
                                    }
                                    if round_simplified && (*entry).simplified==0 {break;}
                                    (*entry).mode &= !mode;did_it=true;
                                } else if !has_rhs {
                                    if (*entry).simplified==0 {reovim_showmap(entry,maps!=h.global_maps(),h);did_it=true;}
                                } else if n!=length {link=ptr::addr_of_mut!((*entry).next);continue;}
                                else if round_simplified && (*entry).simplified==0 {did_it=true;break;}
                                else if (*args).unique {result=5;break 'finish;}
                                else {
                                    (*entry).mode &= !mode;
                                    if (*entry).mode==0 && !did_it {
                                        if !(*entry).alternate.is_null() {
                                            (*(*entry).alternate).alternate=ptr::null_mut();(*entry).alternate=ptr::null_mut();
                                        } else {
                                            h.clear_lua(ptr::addr_of_mut!((*entry).lua_reference));
                                            (*h.input()).free((*entry).text.cast());
                                            (*h.input()).free((*entry).original.cast());
                                            (*h.input()).free((*entry).description.cast());
                                        }
                                        (*entry).text=(*args).rhs;(*entry).original=(*args).original_rhs;
                                        (*entry).lua_reference=(*args).lua_reference;(*entry).noremap=noremap;
                                        (*entry).nowait=i8::from((*args).nowait);(*entry).silent=i8::from((*args).silent);
                                        (*entry).mode=mode;(*entry).simplified=i32::from(round_simplified);
                                        (*entry).expression=i8::from((*args).expression);
                                        (*entry).replace_keycodes=(*args).replace_keycodes;
                                        (*entry).script= *h.current_script();
                                        (*entry).script.line=(*entry).script.line.wrapping_add(retired::reovim_mapping_source_line());
                                        h.lua_script(ptr::addr_of_mut!((*entry).script));
                                        (*entry).description=(*args).description;
                                        *result_slot=entry;did_it=true;
                                    }
                                }
                                if (*entry).mode==0 {free(link,h);continue;}
                                let new_hash=hash((*entry).mode,*(*entry).keys as i32);
                                if !abbreviation && new_hash!=index {
                                    *link=(*entry).next;(*entry).next= *maps.add(new_hash);*maps.add(new_hash)=entry;continue;
                                }
                            }
                        }
                        link=ptr::addr_of_mut!((*entry).next);
                    }
                }
            }
            if maptype==1 {
                if !did_it {if !round_simplified {result=2;}}
                else if *lhs==3 {
                    let target=if maps==buffer_maps {buffer.cast::<u8>().add(BUFFER_CONTROL_C).cast()} else {h.mapped_control_c()};
                    *target &= !mode;
                }
                continue;
            }
            if !has_lhs || !has_rhs {
                if !did_it && !did_local {h.missing_mapping(abbreviation);}
                break 'finish;
            }
            if !did_it {
                *result_slot=reovim_map_add(buffer,maps,abbreviations,lhs,args,noremap,mode,abbreviation,0,0,round_simplified,h);
            }
        }
        if !results[0].is_null() && !results[1].is_null() {
            (*results[0]).alternate=results[1];(*results[1]).alternate=results[0];
        }
    }
    if results.iter().any(|entry|!entry.is_null()) {
        (*args).rhs=ptr::null_mut();(*args).original_rhs=ptr::null_mut();
        (*args).lua_reference= -2;(*args).description=ptr::null_mut();
    }
    result
});
unsafe fn same_prefix(left: *const u8, right: *const u8, length: i32) -> bool {
    unsafe {
        core::slice::from_raw_parts(left, length as usize)
            == core::slice::from_raw_parts(right, length as usize)
    }
}
unsafe fn only_white(mut text: *const u8) -> bool {
    unsafe {
        while matches!(*text, b' ' | b'\t') {
            text = text.add(1);
        }
        *text == 0
    }
}
export!(reovim_do_map,(maptype:i32,argument:*mut u8,mode:i32,abbreviation:bool)->i32,h,{
    let mut args=core::mem::MaybeUninit::<MapArguments>::uninit();
    let parsed=reovim_str_to_mapargs(argument,maptype==1,args.as_mut_ptr(),h);
    let args=args.as_mut_ptr();
    let result=match parsed {
        0=>reovim_buf_do_map(maptype,args,mode,abbreviation,*h.current_buffer(),h),
        1=>1,
        _=>{debug_assert!(false,"Unknown return code from str_to_mapargs");-1}
    };
    (*h.input()).free((*args).rhs.cast());(*h.input()).free((*args).original_rhs.cast());
    result
});
export!(reovim_set_context_in_map_cmd,(expansion:*mut c_void,command:*mut u8,argument:*mut u8,force:bool,abbreviation:bool,unmap:bool,command_index:i32)->*mut u8,h,{
    let context=expansion.cast::<u8>().add(EXPANSION_CONTEXT_OFFSET).cast::<i32>();
    if force && command_index!=COMMAND_MAP && command_index!=COMMAND_UNMAP {
        *context=EXPANSION_NOTHING;
    } else {
        let mut command=command;
        *h.expansion_modes()=if unmap {command_mode(&mut command,i32::from(force||abbreviation))}
            else if abbreviation {24} else {24|71};
        *h.expansion_abbreviation()=abbreviation;
        *context=EXPANSION_MAPPINGS;
        *h.expansion_local()=false;
        let mut argument=argument;
        loop {
            let rest=CStr::from_ptr(argument.cast()).to_bytes();
            let length=if rest.starts_with(b"<buffer>") {*h.expansion_local()=true;8}
                else if [b"<unique>".as_slice(),b"<nowait>",b"<silent>",b"<script>"].iter().any(|prefix|rest.starts_with(prefix)) {8}
                else if rest.starts_with(b"<special>") {9}
                else if rest.starts_with(b"<expr>") {6}
                else {break;};
            argument=argument.add(length);
            while matches!(*argument,b' '|b'\t') {argument=argument.add(1);}
        }
        *expansion.cast::<u8>().add(EXPANSION_PATTERN_OFFSET).cast::<*mut u8>()=argument;
    }
    ptr::null_mut()
});
export!(reovim_map_add,(buffer:*mut c_void,maps:*mut *mut MapBlock,abbreviations:*mut *mut MapBlock,keys:*const u8,args:*mut MapArguments,noremap:i32,mode:i32,abbreviation:bool,script_id:i32,line:i32,simplified:bool)->*mut MapBlock,h,{
    let entry=(*h.input()).allocate(core::mem::size_of::<MapBlock>()).cast::<MapBlock>();
    ptr::write_bytes(entry,0,1);
    if *keys==3 {
        let target=if maps==buffer.cast::<u8>().add(BUFFER_MAPS).cast() {
            buffer.cast::<u8>().add(BUFFER_CONTROL_C).cast::<i32>()
        } else {h.mapped_control_c()};
        *target|=mode;
    }
    let length=CStr::from_ptr(keys.cast()).count_bytes();
    (*entry).keys=(*h.input()).save_string(keys,length);
    (*entry).text=(*args).rhs;(*entry).original=(*args).original_rhs;
    (*entry).lua_reference=(*args).lua_reference;
    (*entry).key_length=length as i32;(*entry).noremap=noremap;
    (*entry).nowait=i8::from((*args).nowait);(*entry).silent=i8::from((*args).silent);
    (*entry).mode=mode;(*entry).simplified=i32::from(simplified);
    (*entry).expression=i8::from((*args).expression);
    (*entry).replace_keycodes=(*args).replace_keycodes;
    if script_id!=0 {
        (*entry).script.id=script_id;(*entry).script.line=line;
    } else {
        (*entry).script= *h.current_script();
        (*entry).script.line=(*entry).script.line.wrapping_add(retired::reovim_mapping_source_line());
        h.lua_script(ptr::addr_of_mut!((*entry).script));
    }
    (*entry).description=(*args).description;
    let link=if abbreviation {abbreviations} else {maps.add(hash(mode,*(*entry).keys as i32))};
    (*entry).next= *link;*link=entry;
    entry
});
export!(reovim_set_maparg_rhs,(original:*const u8,length:usize,lua_reference:i32,script:i32,compatibility:*const u8,args:*mut MapArguments)->(),h,{
    (*args).lua_reference=lua_reference;
    if lua_reference == -2 {
        (*args).original_length=length;
        let copy=(*h.input()).allocate(length+1).cast::<u8>();
        ptr::copy_nonoverlapping(original,copy,length);*copy.add(length)=0;
        (*args).original_rhs=copy;
        if CStr::from_ptr(original.cast()).to_bytes().eq_ignore_ascii_case(b"<nop>") {
            (*args).rhs=(*h.input()).save_string(c"".as_ptr().cast(),0);
            (*args).rhs_length=0;(*args).noop=true;
        } else {
            let mut allocation=ptr::null_mut();
            let replaced=crate::keycodes::reovim_replace_termcodes(original,length,&mut allocation,script,2,ptr::null_mut(),compatibility,h.keys());
            (*args).rhs_length=CStr::from_ptr(replaced.cast()).count_bytes();
            (*args).noop=length!=0 && (*args).rhs_length==0;
            (*args).rhs=replaced;
        }
    } else {
        (*args).original_rhs=(*h.input()).save_string(c"".as_ptr().cast(),0);
        (*args).original_length=0;
        // Lua references are decimal signed integers in the native key protocol.
        let mut bytes=[0u8;64];bytes[..3].copy_from_slice(&[128,253,103]);
        let mut digits=[0u8;10];let mut count=0;let mut number=lua_reference.unsigned_abs();
        loop { digits[count]=b'0'+(number%10) as u8;count+=1;number/=10;if number==0 {break;} }
        let mut end=3;
        if lua_reference<0 {bytes[end]=b'-';end+=1;}
        for digit in digits[..count].iter().rev() {bytes[end]= *digit;end+=1;}
        bytes[end]=13;end+=1;
        (*args).rhs_length=end;
        (*args).rhs=(*h.input()).save_string(bytes.as_ptr(),end);
    }
});
export!(reovim_set_maparg_lhs_rhs,(lhs:*const u8,lhs_length:usize,rhs:*const u8,rhs_length:usize,lua_reference:i32,compatibility:*const u8,args:*mut MapArguments)->bool,h,{
    (*args).lua_reference=lua_reference;
    let mut buffer=[0u8;128];let mut allocation=buffer.as_mut_ptr();let mut simplified=false;
    let replaced=crate::keycodes::reovim_replace_termcodes(lhs,lhs_length,&mut allocation,0,3,&mut simplified,compatibility,h.keys());
    if replaced.is_null() {return false;}
    (*args).lhs_length=CStr::from_ptr(replaced.cast()).count_bytes();
    let count=(*args).lhs_length.min(50);
    ptr::copy_nonoverlapping(replaced,ptr::addr_of_mut!((*args).lhs).cast(),count);
    (*args).lhs[count]=0;
    if simplified {
        let replaced=crate::keycodes::reovim_replace_termcodes(lhs,lhs_length,&mut allocation,0,11,ptr::null_mut(),compatibility,h.keys());
        if replaced.is_null() {return false;}
        (*args).alternate_length=CStr::from_ptr(replaced.cast()).count_bytes();
        let count=(*args).alternate_length.min(50);
        ptr::copy_nonoverlapping(replaced,ptr::addr_of_mut!((*args).alternate_lhs).cast(),count);
        (*args).alternate_lhs[count]=0;
    } else {(*args).alternate_length=0;}
    reovim_set_maparg_rhs(rhs,rhs_length,lua_reference,0,compatibility,args,h);
    true
});
export!(reovim_str_to_mapargs,(text:*const u8,unmap:bool,args:*mut MapArguments)->i32,h,{
    ptr::write_bytes(args,0,1);
    let mut cursor=text;
    while matches!(*cursor,b' '|b'\t') {cursor=cursor.add(1);}
    loop {
        let rest=CStr::from_ptr(cursor.cast()).to_bytes();
        let (length,flag)=if rest.starts_with(b"<buffer>") {(8,0)}
            else if rest.starts_with(b"<nowait>") {(8,3)}
            else if rest.starts_with(b"<silent>") {(8,5)}
            else if rest.starts_with(b"<special>") {(9,8)}
            else if rest.starts_with(b"<script>") {(8,4)}
            else if rest.starts_with(b"<expr>") {(6,1)}
            else if rest.starts_with(b"<unique>") {(8,6)}
            else {break;};
        match flag {
            0=>(*args).buffer=true,1=>(*args).expression=true,3=>(*args).nowait=true,
            4=>(*args).script=true,5=>(*args).silent=true,6=>(*args).unique=true,_=>{}
        }
        cursor=cursor.add(length);
        while matches!(*cursor,b' '|b'\t') {cursor=cursor.add(1);}
    }
    let backslash= !CStr::from_ptr((*h.compatibility()).cast()).to_bytes().contains(&b'B');
    let mut end=cursor;
    while *end!=0 && (unmap || !matches!(*end,b' '|b'\t')) {
        if (*end==22 || (backslash && *end==b'\\')) && *end.add(1)!=0 {end=end.add(1);}
        end=end.add(1);
    }
    let length=end.offset_from(cursor) as usize;
    while matches!(*end,b' '|b'\t') {end=end.add(1);}
    if length>=256 {return 1;}
    let mut lhs=[0u8;256];ptr::copy_nonoverlapping(cursor,lhs.as_mut_ptr(),length);
    if !reovim_set_maparg_lhs_rhs(lhs.as_ptr(),length,end,CStr::from_ptr(end.cast()).count_bytes(),-2,*h.compatibility(),args,h) {return 1;}
    i32::from((*args).lhs_length>50)
});
unsafe fn head(
    buffer: *mut c_void,
    local: bool,
    abbreviation: bool,
    index: usize,
    h: &MappingHost,
) -> *mut *mut MapBlock {
    unsafe {
        if abbreviation {
            if local {
                buffer.cast::<u8>().add(BUFFER_ABBREVIATION).cast()
            } else {
                h.global_abbreviation()
            }
        } else if local {
            buffer
                .cast::<u8>()
                .add(BUFFER_MAPS)
                .cast::<*mut MapBlock>()
                .add(index)
        } else {
            h.global_maps().add(index)
        }
    }
}
unsafe fn free(link: *mut *mut MapBlock, h: &MappingHost) {
    unsafe {
        let entry = *link;
        (*h.input()).free((*entry).keys.cast());
        if !(*entry).alternate.is_null() {
            (*(*entry).alternate).alternate = ptr::null_mut();
        } else {
            h.clear_lua(ptr::addr_of_mut!((*entry).lua_reference));
            (*h.input()).free((*entry).text.cast());
            (*h.input()).free((*entry).original.cast());
            (*h.input()).free((*entry).description.cast());
        }
        *link = (*entry).next;
        (*h.input()).free(entry.cast());
    }
}
export!(reovim_mapblock_free,(link:*mut *mut MapBlock)->(),h,{free(link,h);});
export!(reovim_get_maphash_list,(mode:i32,first:i32)->*mut MapBlock,h,{*h.global_maps().add(hash(mode,first))});
export!(reovim_get_buf_maphash_list,(mode:i32,first:i32)->*mut MapBlock,h,{*head(*h.current_buffer(),true,false,hash(mode,first),h)});
export!(reovim_map_mode_to_chars,(mode:i32,buffer:*mut u8)->(),_h,{
    let mut length=0;
    let mut push=|byte:u8| { *buffer.add(length)=byte;length+=1; };
    if mode & 24 ==24 { push(b'!'); }
    else if mode & 16 !=0 { push(b'i'); }
    else if mode & 32 !=0 { push(b'l'); }
    else if mode & 8 !=0 { push(b'c'); }
    else if mode & 71 ==71 { push(b' '); }
    else {
        if mode & 1 !=0 { push(b'n'); }
        if mode & 4 !=0 { push(b'o'); }
        if mode & 128 !=0 { push(b't'); }
        if mode & 66 ==66 { push(b'v'); }
        else { if mode & 2 !=0 { push(b'x'); }
    if mode & 64 !=0 { push(b's'); } }
    }
    *buffer.add(length)=0;
});
unsafe fn command_mode(command: *mut *mut u8, force: i32) -> i32 {
    unsafe {
        let text = *command;
        let mode = match *text {
            b'i' => 16,
            b'l' => 32,
            b'c' => 8,
            b'n' if *text.add(1) != b'o' => 1,
            b'v' => 66,
            b'x' => 2,
            b's' => 64,
            b'o' => 4,
            b't' => 128,
            _ => return if force != 0 { 24 } else { 71 },
        };
        *command = text.add(1);
        mode
    }
}
export!(reovim_get_map_mode,(command:*mut *mut u8,force:i32)->i32,_h,{command_mode(command,force)});
export!(reovim_get_map_mode_string,(string:*const u8,abbreviation:bool)->i32,_h,{
    let mut cursor=if *string==0 { c" ".as_ptr().cast::<u8>() } else { string };
    let mut mode=0i32;
    while *cursor!=0 {
        mode|=match *cursor {
            b'i'=>16,b'l'=>32,b'c'=>8,b'n'=>1,b'x'=>2,b's'=>64,b'o'=>4,b't'=>128,b'v'=>66,b'!'=>24,b' '=>71,
            _=>return 0,
        };
        cursor=cursor.add(1);
    }
    if abbreviation && mode & !24 !=0 { return 0; }
    if !abbreviation && mode & (mode-1)!=0
        && !((mode & 24 !=0 && mode & !24 ==0) || (mode & 71 !=0 && mode & !71 ==0)) { return 0; }
    mode
});
export!(reovim_map_clear_mode,(buffer:*mut c_void,mode:i32,local:bool,abbreviation:bool)->(),h,{
    for index in 0..if abbreviation { 1 } else { 256 } {
        let mut link=head(buffer,local,abbreviation,index,h);
        while !(*link).is_null() {
            let entry= *link;
            if (*entry).mode & mode !=0 {
                (*entry).mode &= !mode;
                if (*entry).mode==0 { free(link,h);continue; }
                let next_hash=hash((*entry).mode,*(*entry).keys as i32);
                if !abbreviation && next_hash!=index {
                    *link=(*entry).next;
                    let target=head(buffer,local,false,next_hash,h);
                    (*entry).next= *target;*target=entry;continue;
                }
            }
            link=ptr::addr_of_mut!((*entry).next);
        }
    }
});
export!(reovim_map_to_exists_mode,(right:*const u8,mode:i32,abbreviation:bool)->bool,h,{
    for local in [false,true] {
        for index in 0..if abbreviation { 1 } else { 256 } {
            let mut entry= *head(*h.current_buffer(),local,abbreviation,index,h);
            while !entry.is_null() {
                if (*entry).mode & mode !=0 && !strstr((*entry).text,right).is_null() { return true; }
                entry=(*entry).next;
            }
        }
    }
    false
});
export!(reovim_check_map,(keys:*const u8,mode:i32,exact:bool,ignore_modifier:bool,abbreviation:bool,entry_out:*mut *mut MapBlock,local_out:*mut i32,lua_out:*mut i32)->*mut u8,h,{
    *lua_out= -2;
    let length=CStr::from_ptr(keys.cast()).to_bytes().len() as i32;
    for local in [true,false] {
        for index in 0..if abbreviation { 1 } else { 256 } {
            let mut entry= *head(*h.current_buffer(),local,abbreviation,index,h);
            while !entry.is_null() {
                if (*entry).mode & mode !=0 && (!exact || (*entry).key_length==length) {
                    let mut source=(*entry).keys;
                    let mut key_length=(*entry).key_length;
                    if ignore_modifier && key_length>=3 && *source==128 && *source.add(1)==252 {
                        source=source.add(3);key_length-=3;
                    }
                    let compared=key_length.min(length) as usize;
                    if core::slice::from_raw_parts(source,compared)==core::slice::from_raw_parts(keys,compared) {
                        if !entry_out.is_null() { *entry_out=entry; }
                        if !local_out.is_null() { *local_out=i32::from(local); }
                        *lua_out=(*entry).lua_reference;
                        return if (*entry).lua_reference == -2 { (*entry).text } else { ptr::null_mut() };
                    }
                }
                entry=(*entry).next;
            }
        }
    }
    ptr::null_mut()
});
export!(reovim_langmap_set_entry,(from:i32,to:i32)->(),h,{
    debug_assert!((*h.language_array()).len>=0);
    let entries=(*h.language_array()).data.cast::<LanguageEntry>();
    let mut low=0usize;
    let mut high=(*h.language_array()).len as usize;
    while low!=high {
        let middle=(low+high)/2;
        let difference=(*entries.add(middle)).from-from;
        if difference==0 { (*entries.add(middle)).to=to;return; }
        if difference<0 { low=middle+1; }else { high=middle; }
    }
    crate::garray::grow(h.arrays(),h.language_array(),1);
    let target=(*h.language_array()).data.cast::<LanguageEntry>().add(low);
    ptr::copy(target,target.add(1),(*h.language_array()).len as usize-low);
    (*h.language_array()).len+=1;*target=LanguageEntry {from,to};
});
export!(reovim_langmap_adjust_mb,(character:i32)->i32,h,{
    let entries=(*h.language_array()).data.cast::<LanguageEntry>();
    let mut low=0;
    let mut high=(*h.language_array()).len;
    while low!=high {
        let middle=(low+high)/2;
        let difference=(*entries.add(middle as usize)).from-character;
        if difference==0 { return (*entries.add(middle as usize)).to; }
        if difference<0 { low=middle+1; }else { high=middle; }
    }
    character
});
export!(reovim_langmap_init,()->(),h,{
    for index in 0..256 { *h.language_characters().add(index)=index as u8; }
    (*h.language_array()).len=0;(*h.language_array()).maxlen=0;
    (*h.language_array()).itemsize=size_of::<LanguageEntry>() as i32;
    (*h.language_array()).growsize=8;(*h.language_array()).data=ptr::null_mut();
});

unsafe fn advance_cluster(text: *mut u8, h: &MappingHost) -> *mut u8 {
    unsafe {
        text.add(crate::grapheme::reovim_cluster_len(
            text,
            0,
            false,
            h.grapheme_break(),
            *h.arabic_shape() != 0 && *h.terminal_bidi() == 0,
        ) as usize)
    }
}
export!(reovim_did_set_langmap,(arguments:*mut crate::options::OptionSet)->*const u8,h,{
    crate::garray::clear(h.arrays(),h.language_array());
    reovim_langmap_init(h);
    let mut source= *h.language_option();
    while *source!=0 {
        let mut paired=source;
        while *paired!=0 && *paired!=b',' && *paired!=b';' {
            if *paired==92 && *paired.add(1)!=0 { paired=paired.add(1); }
            paired=advance_cluster(paired,h);
        }
        paired=if *paired==b';' { paired.add(1) } else { ptr::null_mut() };
        while *source!=0 {
            if *source==b',' { source=source.add(1);break; }
            if *source==92 && *source.add(1)!=0 { source=source.add(1); }
            let from=crate::utf8::reovim_utf_ptr2char(source);
            let from_pointer=source;
            let mut to=0;
            let mut to_pointer=c"".as_ptr().cast::<u8>();
            if paired.is_null() {
                source=advance_cluster(source,h);
                if *source!=b',' {
                    if *source==92 { source=source.add(1); }
                    to_pointer=source;
                    to=crate::utf8::reovim_utf_ptr2char(source);
                }
            } else if *paired!=b',' {
                if *paired==92 { paired=paired.add(1); }
                to_pointer=paired;
                to=crate::utf8::reovim_utf_ptr2char(paired);
            }
            if to==0 {
                h.missing_character((*arguments).error,(*arguments).error_capacity,from);
                return (*arguments).error;
            }
            if from>=256 { reovim_langmap_set_entry(from,to,h); }
            else {
                if to>255 {
                    h.warn_mapping(from_pointer,crate::utf8::reovim_utf_ptr2len(from_pointer),to_pointer,crate::utf8::reovim_utf_ptr2len(to_pointer));
                }
                *h.language_characters().add((from & 255) as usize)=to as u8;
            }
            source=advance_cluster(source,h);
            if !paired.is_null() {
                paired=advance_cluster(paired,h);
                if *source==b';' {
                    source=paired;
                    if *source!=0 {
                        if *source!=b',' {
                            h.extra_characters((*arguments).error,(*arguments).error_capacity,source);
                            return (*arguments).error;
                        }
                        source=source.add(1);
                    }
                    break;
                }
            }
        }
    }
    ptr::null()
});

export!(reovim_put_escstr,(file:*mut c_void,text:*const u8,what:i32)->i32,h,{
    if *text==0 && what==1 {return i32::from(fputs(c"<Nop>".as_ptr().cast(),file)>=0);}
    let mut cursor=text;
    let mut buffer=[0u8;6];
    while *cursor!=0 {
        let decoded=crate::text_unicode::reovim_text_mb_unescape(&mut cursor,buffer.as_mut_ptr(),128,254,88);
        if !decoded.is_null() {
            for byte in CStr::from_ptr(decoded.cast()).to_bytes() {
                if fputc(*byte as i32,file)<0 {return 0;}
            }
            continue;
        }
        let mut character= *cursor as i32;
        if character==128 && what!=2 {
            let mut modifiers=0;
            if *cursor.add(1)==252 {
                modifiers= *cursor.add(2) as i32;cursor=cursor.add(3);
                let decoded=crate::text_unicode::reovim_text_mb_unescape(&mut cursor,buffer.as_mut_ptr(),128,254,88);
                if decoded.is_null() {character= *cursor as i32;}
                else {character=crate::utf8::reovim_utf_ptr2char(decoded);cursor=cursor.sub(1);}
            }
            if character==128 {
                character=match *cursor.add(1) {
                    254=>128,255=>-(255+(88<<8)),
                    second=>-(second as i32+((*cursor.add(2) as i32)<<8)),
                };
                cursor=cursor.add(2);
            }
            if character<0 || modifiers!=0 {
                let name=crate::keycodes::reovim_get_special_key_name(character,modifiers,h.keys());
                if fputs(name,file)<0 {return 0;}
                cursor=cursor.add(1);continue;
            }
        }
        if character==10 {
            let escaped=if what==2 {c"\\\x16\n"} else {c"<NL>"};
            if fputs(escaped.as_ptr().cast(),file)<0 {return 0;}
            cursor=cursor.add(1);continue;
        }
        if what==2 && (matches!(character,32|9|34|92)) {
            if fputc(92,file)<0 {return 0;}
        } else if (!(32..=126).contains(&character) || character==124
            || (what==0 && character==32) || (what==1 && cursor==text && character==32)
            || (what!=2 && character==60))
            && fputc(22,file)<0 {return 0;}
        if fputc(character,file)<0 {return 0;}
        cursor=cursor.add(1);
    }
    1
});
export!(reovim_makemap,(file:*mut c_void,buffer:*mut c_void)->i32,h,{
    let mut saved_compatibility=false;
    for abbreviation in [false,true] {
        for index in 0..if abbreviation {1} else {256} {
            let mut entry= *head(buffer,!buffer.is_null(),abbreviation,index,h);
            while !entry.is_null() {
                let current=entry;entry=(*current).next;
                if (*current).noremap == -2 || (*current).lua_reference != -2 {continue;}
                if CStr::from_ptr((*current).text.cast()).to_bytes().windows(3).any(|bytes|bytes==[128,253,82]) {continue;}
                let mut prefixes=[0u8;3];
                let mut command=if abbreviation {c"abbr"} else {c"map"};
                match (*current).mode {
                    71=>{},1=>prefixes[0]=b'n',2=>prefixes[0]=b'x',64=>prefixes[0]=b's',4=>prefixes[0]=b'o',
                    3=>prefixes[..2].copy_from_slice(b"nx"),65=>prefixes[..2].copy_from_slice(b"ns"),
                    5=>prefixes[..2].copy_from_slice(b"no"),66=>prefixes[0]=b'v',
                    6=>prefixes[..2].copy_from_slice(b"xo"),68=>prefixes[..2].copy_from_slice(b"so"),
                    67=>prefixes[..2].copy_from_slice(b"nv"),7=>prefixes.copy_from_slice(b"nxo"),
                    69=>prefixes.copy_from_slice(b"nso"),70=>prefixes[..2].copy_from_slice(b"vo"),
                    24=>{if !abbreviation {command=c"map!";}},8=>prefixes[0]=b'c',16=>prefixes[0]=b'i',
                    32=>prefixes[0]=b'l',128=>prefixes[0]=b't',
                    _=>{h.illegal_mode();return 0;}
                }
                for (round,prefix) in prefixes.iter().enumerate() {
                    if round!=0 && *prefix==0 {break;}
                    if !saved_compatibility {
                        saved_compatibility= *(*current).text==0
                            || CStr::from_ptr((*current).text.cast()).to_bytes().iter().any(|byte|matches!(byte,128|10))
                            || CStr::from_ptr((*current).keys.cast()).to_bytes().iter().any(|byte|matches!(byte,128|10));
                        if saved_compatibility && (fputs(c"let s:cpo_save=&cpo".as_ptr().cast(),file)<0
                            || h.put_end_of_line(file)<0 || fputs(c"set cpo&vim".as_ptr().cast(),file)<0
                            || h.put_end_of_line(file)<0) {return 0;}
                    }
                    if *prefix!=0 && fputc(*prefix as i32,file)<0 {return 0;}
                    if (*current).noremap!=0 && fputs(c"nore".as_ptr().cast(),file)<0 {return 0;}
                    if fputs(command.as_ptr().cast(),file)<0 {return 0;}
                    for (enabled,text) in [(!buffer.is_null(),c" <buffer>"),((*current).nowait!=0,c" <nowait>"),
                        ((*current).silent!=0,c" <silent>"),((*current).expression!=0,c" <expr>")] {
                        if enabled && fputs(text.as_ptr().cast(),file)<0 {return 0;}
                    }
                    if fputc(32,file)<0 || reovim_put_escstr(file,(*current).keys,0,h)==0
                        || fputc(32,file)<0 || reovim_put_escstr(file,(*current).text,1,h)==0
                        || h.put_end_of_line(file)<0 {return 0;}
                }
            }
        }
    }
    if saved_compatibility && (fputs(c"let &cpo=s:cpo_save".as_ptr().cast(),file)<0
        || h.put_end_of_line(file)<0 || fputs(c"unlet s:cpo_save".as_ptr().cast(),file)<0
        || h.put_end_of_line(file)<0) {return 0;}
    1
});

export!(reovim_ExpandMappings,(pattern:*mut u8,expression:*mut crate::regex::Match,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{
    use crate::completion::FuzzyString;
    let options=&*h.options();
    let fuzzy=crate::completion::reovim_cmdline_fuzzy_complete(pattern,h.options());
    *count=0;*matches=ptr::null_mut();
    let mut array=GArray {len:0,maxlen:0,itemsize:if fuzzy {core::mem::size_of::<FuzzyString>()} else {core::mem::size_of::<*mut u8>()} as i32,growsize:3,data:ptr::null_mut()};
    let score=|text:*mut u8| {
        if fuzzy {options.fuzzy_string_match(text,pattern)}
        else if crate::regex::reovim_vim_regexec_string(expression,text,0,false,&raw const crate::regex::reovim_regex_host) {0}
        else {i32::MIN}
    };
    let mut append=|text:*mut u8,score:i32| {
        crate::garray::grow(h.arrays(),&mut array,1);
        if fuzzy {
            array.data.cast::<FuzzyString>().add(array.len as usize).write(FuzzyString {index:array.len,text,score});
        } else {*array.data.cast::<*mut u8>().add(array.len as usize)=text;}
        array.len+=1;
    };
    for (index,text) in [c"<silent>",c"<unique>",c"<script>",c"<expr>",c"<buffer>",c"<nowait>",c"<special>"].iter().enumerate() {
        if index==4 && *h.expansion_local() {continue;}
        let value=text.as_ptr().cast::<u8>().cast_mut();
        let value_score=score(value);
        if value_score!=i32::MIN {
            append((*h.input()).save_string(value,text.count_bytes()),value_score);
        }
    }
    for index in 0..if *h.expansion_abbreviation() {1} else {256} {
        // The native abbreviation completion always uses the global list.
        let mut entry=if *h.expansion_abbreviation() {*h.global_abbreviation()}
            else {*head(*h.current_buffer(),*h.expansion_local(),false,index,h)};
        while !entry.is_null() {
            if (*entry).simplified==0 && (*entry).mode & *h.expansion_modes()!=0 {
                let text=reovim_translate_mapping((*entry).keys,*h.compatibility(),h);
                if !text.is_null() {
                    let value_score=score(text);
                    if value_score!=i32::MIN {append(text,value_score);}
                    else {(*h.input()).free(text.cast());}
                }
            }
            entry=(*entry).next;
        }
    }
    if array.len==0 {return 0;}
    if fuzzy {options.fuzzy_string_convert(array.data.cast(),matches,array.len,false);}
    else {*matches=array.data.cast();}
    let mut result=array.len;
    if result>1 {
        if !fuzzy {(*h.arrays()).sort(*matches,result);}
        let mut kept=0usize;
        for index in 1..array.len as usize {
            let text= *(*matches).add(index);
            if CStr::from_ptr((*(*matches).add(kept)).cast()) != CStr::from_ptr(text.cast()) {
                kept+=1;*(*matches).add(kept)=text;
            } else {(*h.input()).free(text.cast());result-=1;}
        }
    }
    *count=result;
    i32::from(result!=0)
});

unsafe fn api_text(text: *mut u8) -> ApiObject {
    unsafe {
        ApiObject {
            kind: 4,
            data: ApiData {
                string: ApiString {
                    data: text,
                    size: if text.is_null() {
                        0
                    } else {
                        CStr::from_ptr(text.cast()).count_bytes()
                    },
                },
            },
        }
    }
}
fn api_number(number: i64) -> ApiObject {
    ApiObject {
        kind: 2,
        data: ApiData { integer: number },
    }
}
unsafe fn put_pair(dict: &mut ApiDict, key: &CStr, value: ApiObject) {
    unsafe {
        dict.items.add(dict.size).write(ApiPair {
            key: ApiString {
                data: key.as_ptr().cast_mut().cast(),
                size: key.count_bytes(),
            },
            value,
        });
        dict.size += 1;
    }
}
export!(reovim_mapblock_fill_dict,(entry:*const MapBlock,alternate:*const u8,buffer:i32,abbreviation:bool,compatible:bool,arena:*mut crate::script::api_object::UiArena)->ApiDict,h,{
    let cap = 17
        + usize::from(!(*entry).description.is_null())
        + usize::from(!alternate.is_null());
    let mut dict = (*h.options()).arena_dict(arena.cast(), cap);
    let lhs=h.special_arena((*entry).keys,compatible,!compatible,arena);
    let mode=(*h.options()).cmdline_arena_alloc(arena,7,false);reovim_map_mode_to_chars((*entry).mode,mode,h);
    let noremap=if !compatible && (*entry).noremap== -2 {2} else {i64::from((*entry).noremap!=0)};
    let reference=(*entry).lua_reference;
    if let Some(id)=steel_keymap_ref(reference) {
        let owned=script::copy_ref(ScriptEngine::Steel,id);
        put_pair(&mut dict,c"callback",script::api_object::script_ref_object(ScriptEngine::Steel,owned));
    } else if reference!= -2 {
        put_pair(&mut dict,c"callback",ApiObject{kind:7,data:ApiData{integer:h.retain_lua(reference) as i64}});
    } else {put_pair(&mut dict,c"rhs",api_text(if compatible {(*entry).original} else {h.special_arena((*entry).text,false,true,arena)}));}
    if !(*entry).description.is_null() {put_pair(&mut dict,c"desc",api_text((*entry).description));}
    put_pair(&mut dict,c"lhs",api_text(lhs));put_pair(&mut dict,c"lhsraw",api_text((*entry).keys));
    if !alternate.is_null() {put_pair(&mut dict,c"lhsrawalt",api_text(alternate.cast_mut()));}
    for (key,value) in [
        (c"noremap",noremap),(c"script",i64::from((*entry).noremap== -2)),
        (c"expr",i64::from((*entry).expression!=0)),(c"silent",i64::from((*entry).silent!=0)),
        (c"sid",(*entry).script.id as i64),(c"scriptversion",1),(c"lnum",(*entry).script.line as i64),(c"buffer",buffer as i64),
    ] {put_pair(&mut dict,key,api_number(value));}
    if !compatible {put_pair(&mut dict,c"buf",api_number(buffer as i64));}
    for (key,value) in [(c"nowait",i64::from((*entry).nowait!=0)),(c"replace_keycodes",i64::from((*entry).replace_keycodes))] {put_pair(&mut dict,key,api_number(value));}
    put_pair(&mut dict,c"mode",api_text(mode));put_pair(&mut dict,c"abbr",api_number(i64::from(abbreviation)));put_pair(&mut dict,c"mode_bits",api_number((*entry).mode as i64));dict
});
export!(reovim_f_hasmapto,(arguments:*mut Value,result:*mut Value,_data:super::HistoryFunctionData)->(),h,{
    let _values=(*(*h.options()).windows()).values();
    let name=crate::value::typval_retired::reovim_value_string(arguments,ptr::null_mut(),false);let mut buffer=[0u8;65];let mut abbreviation=false;
    let mode=if (*arguments.add(1)).kind==0 {c"nvo".as_ptr().cast()} else {
        let mode=crate::value::typval_retired::reovim_value_string(arguments.add(1),buffer.as_mut_ptr(),false);
        if (*arguments.add(2)).kind!=0 {abbreviation=(*h.input()).value_number(arguments.add(2))!=0;}
        mode
    };
    (*result).data.number=i64::from(reovim_map_to_exists(name,mode,abbreviation,h));
});
export!(reovim_get_maparg,(arguments:*mut Value,result:*mut Value,exact:i32)->(),h,{
    let values=(*(*h.options()).windows()).values();(*result).kind=2;(*result).data.string=ptr::null_mut();
    let keys=crate::value::typval_retired::reovim_value_string(arguments,ptr::null_mut(),false).cast_mut();if *keys==0 {return;}
    let mut buffer=[0u8;65];let mut abbreviation=false;let mut dictionary=false;
    let mode=if (*arguments.add(1)).kind!=0 {
        let mode=crate::value::typval_retired::reovim_value_string(arguments.add(1),buffer.as_mut_ptr(),true);
        if (*arguments.add(2)).kind!=0 {abbreviation=(*h.input()).value_number(arguments.add(2))!=0;
            if (*arguments.add(3)).kind!=0 {dictionary=(*h.input()).value_number(arguments.add(3))!=0;}
        }
        mode
    } else {c"".as_ptr().cast()};
    if mode.is_null() {return;}
    let mut mode=mode.cast_mut();let mode=reovim_get_map_mode(&mut mode,0,h);
    let mut allocation=ptr::null_mut();let mut alternate=ptr::null_mut();let mut simplified=false;
    let left=crate::keycodes::reovim_replace_termcodes(keys,CStr::from_ptr(keys.cast()).count_bytes(),&mut allocation,0,3,&mut simplified,*h.compatibility(),h.keys());
    let mut entry=ptr::null_mut();let mut local=0;let mut lua= -2;
    let mut right=reovim_check_map(left,mode,exact!=0,false,abbreviation,&mut entry,&mut local,&mut lua,h);
    if simplified {
        crate::keycodes::reovim_replace_termcodes(keys,CStr::from_ptr(keys.cast()).count_bytes(),&mut alternate,0,11,ptr::null_mut(),*h.compatibility(),h.keys());
        right=reovim_check_map(alternate,mode,exact!=0,false,abbreviation,&mut entry,&mut local,&mut lua,h);
    }
    if !dictionary {
        if !right.is_null() {(*result).data.string=if *right==0 {(*h.input()).save_string(c"<Nop>".as_ptr().cast(),5)} else {h.special_save(right,false,false)};}
        else if lua!= -2 {(*result).data.string=h.lua_description((*entry).lua_reference,ptr::null_mut());}
    } else if !entry.is_null() && (!right.is_null() || lua!= -2) {
        let mut arena=crate::script::api_object::UiArena{current_block:ptr::null_mut(),position:0,size:0};
        let dict=reovim_mapblock_fill_dict(entry,if simplified {left} else {ptr::null_mut()},local,abbreviation,true,&mut arena,h);
        h.dict_to_value(dict,result);let memory=(*h.options()).cmdline_arena_finish(&mut arena);(*h.options()).cmdline_arena_free(memory);
    } else {crate::value::reovim_tv_dict_alloc_ret(values,result);}
    (*h.input()).free(allocation.cast());(*h.input()).free(alternate.cast());
});
export!(reovim_f_maparg,(arguments:*mut Value,result:*mut Value,_data:super::HistoryFunctionData)->(),h,{reovim_get_maparg(arguments,result,1,h)});
export!(reovim_f_mapcheck,(arguments:*mut Value,result:*mut Value,_data:super::HistoryFunctionData)->(),h,{reovim_get_maparg(arguments,result,0,h)});
export!(reovim_f_maplist,(arguments:*mut Value,result:*mut Value,_data:super::HistoryFunctionData)->(),h,{
    let values=(*(*h.options()).windows()).values();let abbreviation=(*arguments).kind!=0 && h.boolean(arguments)!=0;
    crate::value::reovim_tv_list_alloc_ret(values,result,-1);
    for local in 0..=1 {
        for hash in 0..if abbreviation {1} else {256} {
            let mut entry=if abbreviation {if local!=0 {*(*h.current_buffer()).cast::<u8>().add(BUFFER_ABBREVIATION).cast::<*mut MapBlock>()} else {*h.global_abbreviation()}}
                else if local!=0 {*(*h.current_buffer()).cast::<u8>().add(BUFFER_MAPS).cast::<*mut MapBlock>().add(hash)} else {*h.global_maps().add(hash)};
            while !entry.is_null() {
                if (*entry).simplified==0 {
                    let mut allocation=ptr::null_mut();let mut simplified=false;
                    let mut arena=crate::script::api_object::UiArena{current_block:ptr::null_mut(),position:0,size:0};
                    let left=h.special_arena((*entry).keys,true,false,&mut arena);
                    crate::keycodes::reovim_replace_termcodes(left,CStr::from_ptr(left.cast()).count_bytes(),&mut allocation,0,3,&mut simplified,*h.compatibility(),h.keys());
                    let dict=reovim_mapblock_fill_dict(entry,if simplified {allocation} else {ptr::null_mut()},local,abbreviation,true,&mut arena,h);
                    let mut value=Value{kind:0,lock:0,data:Payload{pointer:ptr::null_mut()}};h.dict_to_value(dict,&mut value);assert_eq!(value.kind,5);
                    crate::value::reovim_tv_list_append_dict(values,(*result).data.list,value.data.dict);
                    let memory=(*h.options()).cmdline_arena_finish(&mut arena);(*h.options()).cmdline_arena_free(memory);(*h.input()).free(allocation.cast());
                }
                entry=(*entry).next;
            }
        }
    }
});
export!(reovim_keymap_array,(mode:ApiString,buffer:*mut c_void,arena:*mut crate::script::api_object::UiArena)->ApiArray,h,{
    let mut command=if mode.size>0 {mode.data} else {c"m".as_ptr().cast_mut().cast()};let force= *command==b'!';
    let mode_bits=reovim_get_map_mode(&mut command,i32::from(force),h);
    if force {assert_eq!(command,mode.data);command=command.add(1);}
    let abbreviation=mode_bits & 24!=0 && *command==b'a';
    let buffer_number=if buffer.is_null() {0} else {*buffer.cast::<u8>().add(BUFFER_HANDLE).cast::<i32>()};
    let buckets = if abbreviation { 1 } else { 256 };
    let mut count: usize = 0;
    for hash in 0..buckets {
        let mut entry = if abbreviation {
            if buffer.is_null() {
                *h.global_abbreviation()
            } else {
                *buffer.cast::<u8>().add(BUFFER_ABBREVIATION).cast::<*mut MapBlock>()
            }
        } else if buffer.is_null() {
            *h.global_maps().add(hash)
        } else {
            *buffer.cast::<u8>().add(BUFFER_MAPS).cast::<*mut MapBlock>().add(hash)
        };
        while !entry.is_null() {
            if (*entry).simplified == 0 && mode_bits & (*entry).mode != 0 {
                count += 1;
            }
            entry = (*entry).next;
        }
    }
    let items = if count > 0 {
        (*h.options())
            .cmdline_arena_alloc(arena, count * core::mem::size_of::<ApiObject>(), true)
            .cast::<ApiObject>()
    } else {
        ptr::null_mut()
    };
    let mut idx: usize = 0;
    for hash in 0..buckets {
        let mut entry = if abbreviation {
            if buffer.is_null() {
                *h.global_abbreviation()
            } else {
                *buffer.cast::<u8>().add(BUFFER_ABBREVIATION).cast::<*mut MapBlock>()
            }
        } else if buffer.is_null() {
            *h.global_maps().add(hash)
        } else {
            *buffer.cast::<u8>().add(BUFFER_MAPS).cast::<*mut MapBlock>().add(hash)
        };
        while !entry.is_null() {
            if (*entry).simplified == 0 && mode_bits & (*entry).mode != 0 {
                let alternate = if (*entry).alternate.is_null() {
                    ptr::null_mut()
                } else {
                    (*(*entry).alternate).keys
                };
                let dict = reovim_mapblock_fill_dict(
                    entry,
                    alternate,
                    buffer_number,
                    abbreviation,
                    false,
                    arena,
                    h,
                );
                items.add(idx).write(ApiObject {
                    kind: 6,
                    data: ApiData { dict },
                });
                idx += 1;
            }
            entry = (*entry).next;
        }
    }
    ApiArray {
        size: idx,
        capacity: count,
        items,
    }
});
export!(reovim_do_exmap,(command:*mut c_void,abbreviation:i32)->(),h,{
    let mut text= *command.cast::<u8>().add(crate::options::COMPLETION_EX_COMMAND).cast::<*mut u8>();
    let force= *command.cast::<u8>().add(crate::options::EX_FORCE).cast::<bool>();let mode=reovim_get_map_mode(&mut text,i32::from(force || abbreviation!=0),h);
    let map_type=match *text {b'n'=>2,b'u'=>1,_=>0};let mut args:MapArguments=core::mem::zeroed();
    let argument= *command.cast::<u8>().add(crate::input::EX_ARGUMENT).cast::<*mut u8>();
    let parsed=reovim_str_to_mapargs(argument,map_type==1,&mut args,h);
    if parsed==0 {
        match reovim_buf_do_map(map_type,&mut args,mode,abbreviation!=0,*h.current_buffer(),h) {
            1=>{(crate::value::typval_retired::reovim_value_message)(h.invalid_argument());},
            2=>{(crate::value::typval_retired::reovim_value_message)(h.no_mapping()[usize::from(abbreviation!=0)]);},
            code @ (5|6)=>h.exists_error(code,abbreviation!=0,args.lhs.as_ptr()),_=>{},
        }
    } else if parsed==1 {(crate::value::typval_retired::reovim_value_message)(h.invalid_argument());}
    else {debug_assert!(false,"Unknown str_to_mapargs return code");}
    (*h.input()).free(args.rhs.cast());(*h.input()).free(args.original_rhs.cast());
});

export!(reovim_f_mapset,(arguments:*mut Value,_result:*mut Value,_data:super::HistoryFunctionData)->(),h,{
    if (*h.input()).check_secure() {return;}
    let values=(*(*h.options()).windows()).values();let mut number_buffer=[0u8;65];
    let dictionary;let abbreviation;
    let mode_text=if (*arguments).kind==5 {
        dictionary=(*arguments).data.dict;
        let mode=h.dictionary_string(dictionary,c"mode".as_ptr().cast(),false);
        abbreviation=crate::value::reovim_tv_dict_get_bool(values,dictionary,c"abbr".as_ptr().cast(),-1) as i32;
        if mode.is_null() || abbreviation<0 {(crate::value::typval_retired::reovim_value_message)(h.missing_entries());return;}
        mode.cast_const()
    } else {
        let mode=crate::value::typval_retired::reovim_value_string(arguments,number_buffer.as_mut_ptr(),true);if mode.is_null() {return;}
        abbreviation=h.boolean(arguments.add(1)) as i32;
        if crate::value::expression::reovim_tv_check_for_dict_arg(h.expression_host(),arguments,2)==0 {return;}
        dictionary=(*arguments.add(2)).data.dict;mode
    };
    let mode=reovim_get_map_mode_string(mode_text,abbreviation!=0,h);
    if mode==0 {h.illegal_map_mode(mode_text);return;}
    let lhs=h.dictionary_string(dictionary,c"lhs".as_ptr().cast(),false);
    let raw=h.dictionary_string(dictionary,c"lhsraw".as_ptr().cast(),false);
    let alternate=h.dictionary_string(dictionary,c"lhsrawalt".as_ptr().cast(),false);
    let mut right=h.dictionary_string(dictionary,c"rhs".as_ptr().cast(),false);let mut lua= -2;
    let callback=crate::value::reovim_tv_dict_find(values,dictionary,c"callback".as_ptr().cast(),8);
    if !callback.is_null() && (*callback).value.kind==3 {
        let function=h.find_function((*callback).value.data.string);
        if !function.is_null() {
            if *function.cast::<u8>().add(FUNCTION_FLAGS).cast::<i32>() & 0x800!=0 {
                lua=h.retain_lua(*function.cast::<u8>().add(FUNCTION_LUA).cast::<i32>());right=c"".as_ptr().cast_mut().cast();
            } else if let Some((ScriptEngine::Steel,id))=(*function.cast::<crate::value::expression::evaluator::userfunc::Function>()).script_ref() {
                let owned=script::copy_ref(ScriptEngine::Steel,id);
                if let Some(slot)=steel_keymap_slot(owned) {
                    lua=slot;right=c"".as_ptr().cast_mut().cast();
                } else {
                    script::free_ref(ScriptEngine::Steel,owned);
                }
            }
        }
    }
    if lhs.is_null() || raw.is_null() || right.is_null() {(crate::value::typval_retired::reovim_value_message)(h.missing_entries());h.free_lua(lua);return;}
    let mut noremap=if crate::value::reovim_tv_dict_get_number_def(values,dictionary,c"noremap".as_ptr().cast(),0)!=0 {-1} else {0};
    if crate::value::reovim_tv_dict_get_number_def(values,dictionary,c"script".as_ptr().cast(),0)!=0 {noremap= -2;}
    let mut args:MapArguments=core::mem::zeroed();
    args.expression=crate::value::reovim_tv_dict_get_number_def(values,dictionary,c"expr".as_ptr().cast(),0)!=0;
    args.silent=crate::value::reovim_tv_dict_get_number_def(values,dictionary,c"silent".as_ptr().cast(),0)!=0;
    args.nowait=crate::value::reovim_tv_dict_get_number_def(values,dictionary,c"nowait".as_ptr().cast(),0)!=0;
    args.replace_keycodes=crate::value::reovim_tv_dict_get_number_def(values,dictionary,c"replace_keycodes".as_ptr().cast(),0)!=0;
    args.description=h.dictionary_string(dictionary,c"desc".as_ptr().cast(),true);
    let script=crate::value::reovim_tv_dict_get_number_def(values,dictionary,c"sid".as_ptr().cast(),0) as i32;
    let line=crate::value::reovim_tv_dict_get_number_def(values,dictionary,c"lnum".as_ptr().cast(),0) as i32;
    let local=crate::value::reovim_tv_dict_get_number_def(values,dictionary,c"buffer".as_ptr().cast(),0)!=0;
    reovim_set_maparg_rhs(right,CStr::from_ptr(right.cast()).count_bytes(),lua,script,*h.compatibility(),&mut args,h);
    let maps=if local {(*h.current_buffer()).cast::<u8>().add(BUFFER_MAPS).cast::<*mut MapBlock>()} else {h.global_maps()};
    let abbreviations=if local {(*h.current_buffer()).cast::<u8>().add(BUFFER_ABBREVIATION).cast::<*mut MapBlock>()} else {h.global_abbreviation()};
    let mut unmap:MapArguments=core::mem::zeroed();unmap.lua_reference= -2;
    reovim_set_maparg_lhs_rhs(lhs,CStr::from_ptr(lhs.cast()).count_bytes(),c"".as_ptr().cast(),0,-2,*h.compatibility(),&mut unmap,h);unmap.buffer=local;
    reovim_buf_do_map(3,&mut unmap,mode,abbreviation!=0,*h.current_buffer(),h);(*h.input()).free(unmap.rhs.cast());(*h.input()).free(unmap.original_rhs.cast());
    let first=reovim_map_add(*h.current_buffer(),maps,abbreviations,raw,&mut args,noremap,mode,abbreviation!=0,script,line,false,h);
    let second=if !alternate.is_null() {reovim_map_add(*h.current_buffer(),maps,abbreviations,alternate,&mut args,noremap,mode,abbreviation!=0,script,line,true,h)} else {ptr::null_mut()};
    if !first.is_null() && !second.is_null() {(*first).alternate=second;(*second).alternate=first;}
});

unsafe fn previous_character(h: &MappingHost, line: *mut u8, text: *mut u8) -> *mut u8 {
    unsafe {
        if text <= line {
            return text;
        }
        let previous = text.sub(1);
        previous.sub(crate::value::mbyte::reovim_utf_head_off(
            line,
            previous,
            (*h.options()).mbyte(),
        ) as usize)
    }
}
export!(reovim_check_abbr,(character:i32,line:*mut u8,column:i32,minimum:i32)->bool,h,{

    if (*crate::input::buffer::buffer_hf::type_buffer()).no_abbreviation!=0 || (super::buffer::reovim_noremap_keys(h.buffers()) && character!=29) || column==0 {return false;}
    let mut previous=previous_character(h,line,line.add(column as usize));let mut identifier=true;
    let vim_abbreviation=if !h.word_character(previous) {true} else {
        if previous>line {identifier=h.word_character(previous_character(h,line,previous));}false
    };
    let mut characters=1;
    while previous>line.add(minimum as usize) {
        previous=previous_character(h,line,previous);
        if matches!(*previous,9..=13|32) || (!vim_abbreviation && identifier!=h.word_character(previous)) {
            previous=previous.add(crate::grapheme::reovim_cluster_len(previous,0,false,h.grapheme_break(),*h.arabic_shape()!=0 && *h.terminal_bidi()==0) as usize);break;
        }
        characters+=1;
    }
    let start=(previous.offset_from(line) as i32).max(minimum);if start>=column {return false;}
    let word=line.add(start as usize);let length=column-start;
    let mut entry= *(*h.current_buffer()).cast::<u8>().add(BUFFER_ABBREVIATION).cast::<*mut MapBlock>();let mut global= *h.global_abbreviation();
    if entry.is_null() {entry=global;global=ptr::null_mut();}
    while !entry.is_null() {
        let mut key=(*entry).keys;let mut key_length=(*entry).key_length;
        if CStr::from_ptr(key.cast()).to_bytes().contains(&128) {
            key=(*h.input()).save_string(key,CStr::from_ptr(key.cast()).count_bytes());
            crate::text_unicode::reovim_text_unescape_keys(key,128,254,88);key_length=CStr::from_ptr(key.cast()).count_bytes() as i32;
        }
        let matched=(*entry).mode & *(*h.options()).state()!=0 && key_length==length && strncmp(key.cast(),word.cast(),length as usize)==0;
        if key!=(*entry).keys {(*h.input()).free(key.cast());}
        if matched {break;}
        if (*entry).next.is_null() {entry=global;global=ptr::null_mut();} else {entry=(*entry).next;}
    }
    if entry.is_null() {return false;}
    let mut character=character;let mut typed=[0u8;32];let mut size=0;
    if character!=29 {
        if character<0 || character==128 {
            typed[0]=128;typed[1]=if character==128 {254} else {character.wrapping_neg() as u8};typed[2]=if character==128 {88} else {(character.wrapping_neg() as u32>>8) as u8};size=3;
        } else {
            if character<256 && !(32..=126).contains(&character) {typed[0]=22;size=1;}
            if character>=256 {character-=256;}
            let encoded=crate::unicode::reovim_utf_char2bytes(character,typed.as_mut_ptr().add(size));typed[size+encoded as usize]=0;
            let escaped=crate::text_unicode::reovim_text_escape_keys(typed.as_ptr().add(size),128,254,88,crate::options::retired::xmalloc);
            if !escaped.is_null() {let length=CStr::from_ptr(escaped.cast()).count_bytes();ptr::copy(escaped,typed.as_mut_ptr().add(size),length);size+=length;(*h.input()).free(escaped.cast());}
        }
        typed[size]=0;super::buffer::reovim_ins_typebuf(typed.as_mut_ptr(),1,0,true,(*entry).silent!=0,h.buffers());
    }
    // Expression evaluation may delete the mapping; retain only copied flags afterwards.
    let noremap=(*entry).noremap;let silent=(*entry).silent!=0;let expression=(*entry).expression!=0;
    let right=if expression {reovim_eval_map_expr(entry,character,h)} else {(*entry).text};
    if !right.is_null() {
        super::buffer::reovim_ins_typebuf(right,noremap,0,true,silent,h.buffers());
        (*crate::input::buffer::buffer_hf::type_buffer()).no_abbreviation+=CStr::from_ptr(right.cast()).count_bytes() as i32+size as i32+1;
        if expression {(*h.input()).free(right.cast());}
    }
    typed[0]=8;typed[1]=0;
    for _ in 0..characters {super::buffer::reovim_ins_typebuf(typed.as_mut_ptr(),1,0,true,silent,h.buffers());}
    true
});

export!(reovim_eval_map_expr,(entry:*mut MapBlock,character:i32)->*mut u8,h,{
    let mut expression=ptr::null_mut();
    if (*entry).lua_reference== -2 {
        expression=(*h.input()).save_string((*entry).text,CStr::from_ptr((*entry).text.cast()).count_bytes());
        crate::text_unicode::reovim_text_unescape_keys(expression,128,254,88);
    }
    let replace=(*entry).replace_keycodes;
    *h.expression_lock()+=1;h.set_character(character);
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
    let saved_cursor=cursor.read();let saved_column= *h.message_column();let saved_row= *h.message_row();
    let mut text=ptr::null_mut();
    let reference=(*entry).lua_reference;
    if let Some(id)=steel_keymap_ref(reference) {
        if let Some(Object::Str(result))=script::call_reported(ScriptEngine::Steel,id,&[]) {
            let bytes=result.as_bytes();
            let length=bytes.iter().position(|&byte|byte==0).unwrap_or(bytes.len());
            text=crate::allocation::xmemdupz(bytes.as_ptr().cast(),length);
        }
    } else if reference!= -2 {
        let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};let result=h.call_lua(reference,&mut error);
        if result.kind==4 {
            let string=result.data.string;let mut length=0;
            while length<string.size && *string.data.add(length)!=0 {length+=1;}
            text=(*h.input()).allocate(length+1).cast();if length>0 {ptr::copy_nonoverlapping(string.data,text,length);}*text.add(length)=0;
        }
        h.free_object(result);
        if error.kind!= -1 {h.report_lua_error(error.message);h.clear_error(&mut error);}
    } else {text=h.eval_string(expression,false,false);(*h.input()).free(expression.cast());}
    *h.expression_lock()-=1;
    let cursor=(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();cursor.write(saved_cursor);
    *h.message_column().cast_mut()=saved_column;*h.message_row()=saved_row;
    if text.is_null() {return ptr::null_mut();}
    let mut result=ptr::null_mut();
    if replace {crate::keycodes::reovim_replace_termcodes(text,CStr::from_ptr(text.cast()).count_bytes(),&mut result,0,2,ptr::null_mut(),*h.compatibility(),h.keys());}
    else {result=crate::text_unicode::reovim_text_escape_keys(text,128,254,88,crate::options::retired::xmalloc);}
    (*h.input()).free(text.cast());result
});

export!(reovim_modify_keymap,(channel:u64,buffer:i32,unmap:bool,mode:ApiString,lhs:ApiString,rhs:ApiString,options:*mut KeymapOptions,error:*mut crate::decoration::ApiError)->(),h,{
    let mut lua= -2;
    if !options.is_null() && (*options).present & h.callback_present()!=0 {
        lua=(*options).callback;(*options).callback= -2;
    }
    let global=buffer== -1;let buffer=if global {0} else {buffer};let target=h.find_buffer(buffer,error);
    if target.is_null() {h.free_lua(lua);return;}
    let saved=h.set_script(channel);let mut args:MapArguments=core::mem::zeroed();args.lua_reference=lua;
    if !options.is_null() {
        args.nowait=(*options).nowait;args.noremap=(*options).noremap;args.silent=(*options).silent;args.script=(*options).script;
        args.expression=(*options).expression;args.unique=(*options).unique;args.replace_keycodes=(*options).replace_keycodes;
        if (*options).present & h.description_present()!=0 {
            let text=(*options).description;let mut length=0;while length<text.size && *text.data.add(length)!=0 {length+=1;}
            args.description=(*h.input()).allocate(length+1).cast();if length>0 {ptr::copy_nonoverlapping(text.data,args.description,length);}*args.description.add(length)=0;
        }
    }
    args.buffer= !global;
    'mapping: {
        if args.replace_keycodes && !args.expression {h.api_error(error,true,cr#""replace_keycodes" requires "expr""#.as_ptr().cast(),ptr::null());break 'mapping;}
        if !reovim_set_maparg_lhs_rhs(lhs.data,lhs.size,rhs.data,rhs.size,lua,*h.compatibility(),&mut args,h) || args.lhs_length>50 || args.alternate_length>50 {
            h.api_error(error,true,c"LHS exceeds maximum map length: %s".as_ptr().cast(),lhs.data);break 'mapping;
        }
        let mut command=if mode.size>0 {mode.data} else {c"m".as_ptr().cast_mut().cast()};let force= *command==b'!';
        let mode_bits=reovim_get_map_mode(&mut command,i32::from(force),h);if force {assert_eq!(command,mode.data);command=command.add(1);}
        let abbreviation=mode_bits & 24!=0 && *command==b'a';if abbreviation {command=command.add(1);}
        if mode.size>0 && command.offset_from(mode.data) as usize!=mode.size {h.api_error(error,true,cr#"Invalid mode shortname: "%s""#.as_ptr().cast(),mode.data);break 'mapping;}
        if args.lhs_length==0 {h.api_error(error,true,c"Invalid (empty) LHS".as_ptr().cast(),ptr::null());break 'mapping;}
        let noremap=args.noremap;assert!(!(unmap && noremap));
        if !unmap && lua== -2 && args.rhs_length==0 && !args.noop {
            if rhs.size==0 {args.noop=true;} else {std::process::abort();}
        } else if unmap && (args.rhs_length!=0 || args.lua_reference!= -2) {
            if args.rhs_length!=0 {h.api_error(error,true,c"Gave nonempty RHS in unmap command: %s".as_ptr().cast(),args.rhs);}
            else {h.api_error(error,true,c"Gave nonempty RHS for unmap".as_ptr().cast(),ptr::null());}
            break 'mapping;
        }
        let map_type=if unmap {1} else if noremap {2} else {0};
        match reovim_buf_do_map(map_type,&mut args,mode_bits,abbreviation,target,h) {
            0=>{},1=>h.api_error(error,false,h.invalid_argument(),ptr::null()),2=>h.api_error(error,false,h.no_mapping()[0],ptr::null()),
            code @ (5|6)=>{let index=(code-5) as usize*2+usize::from(abbreviation);h.api_error(error,false,h.api_exists_errors()[index],lhs.data);},
            _=>{debug_assert!(false,"Unrecognized buf_do_map return code");},
        }
    }
    *h.current_script().cast_mut()=saved;
    h.clear_lua(&mut args.lua_reference);(*h.input()).free(args.rhs.cast());(*h.input()).free(args.original_rhs.cast());(*h.input()).free(args.description.cast());
});

pub mod entry;
pub mod retired;
