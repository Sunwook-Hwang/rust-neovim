//! Production callback defaults enter Rust owners without a C parent relay.
//! Custom Host callbacks and the public Native spell ABI remain available.
use super::{
    characters, dictionary, file_read, language, lookup, navigation, output, phonetic,
    retired::{
        reovim_spell_character_host, reovim_spell_dictionary_host, reovim_spell_file_read_host,
        reovim_spell_language_host, reovim_spell_lookup_host, reovim_spell_navigation_host,
        reovim_spell_output_host,
    },
};
use crate::command::ranges::Exarg;
use core::{ffi::c_void, ptr};

macro_rules! direct_export {
    ($name:ident, ($($a:ident:$t:ty),*) -> $r:ty, $body:expr) => {
        /// # Safety
        /// Production Native callback arguments obey their existing live editor ownership contracts.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name($($a:$t),*) -> $r {
            unsafe { $body }
        }
    };
}
macro_rules! direct {
    ($name:ident, ($($a:ident:$t:ty),*) -> $r:ty, $body:expr) => {
        /// # Safety
        /// Production Native callback arguments obey their existing live editor ownership contracts.
        pub unsafe extern "C-unwind" fn $name($($a:$t),*) -> $r {
            unsafe { $body }
        }
    };
}
direct_export!(reovim_spell_lookup_check_direct,(w:*mut c_void,p:*mut u8,a:*mut i32,c:*mut i32,n:bool)->usize,lookup::reovim_spell_lookup_check(w,p,a,c,n,&reovim_spell_lookup_host));
direct_export!(reovim_spell_navigation_move_direct,(w:*mut c_void,d:i32,b:i32,c:bool,a:*mut i32)->usize,navigation::reovim_spell_navigation_move(w,d,b,c,a,&reovim_spell_navigation_host));
direct_export!(reovim_spell_word_end_direct,(p:*mut u8,w:*mut c_void)->*mut u8,characters::reovim_spell_word_end(p,w,&reovim_spell_character_host));
direct!(reovim_spell_word_start_direct,(c:i32)->i32,navigation::reovim_spell_navigation_word_start(c,&reovim_spell_navigation_host));
direct!(reovim_spell_expand_cap_direct,(c:i32)->(),navigation::reovim_spell_navigation_expand_cap(c,&reovim_spell_navigation_host));
direct!(reovim_spell_previous_direct,(w:*mut c_void)->usize,navigation::reovim_spell_navigation_move(w,-1,0,true,ptr::null_mut(),&reovim_spell_navigation_host));
direct!(reovim_spell_dump_direct,(p:*mut u8,i:i32,d:*mut i32,f:i32)->(),output::reovim_spell_output_dump(p,i,d,f,&reovim_spell_output_host));
direct_export!(reovim_spell_repall_direct,(e:*mut Exarg)->(),output::reovim_spell_output_replace(e,&reovim_spell_output_host));
direct_export!(reovim_spell_info_direct,(e:*mut Exarg)->(),output::reovim_spell_output_info(e,&reovim_spell_output_host));
direct_export!(reovim_spell_ex_dump_direct,(e:*mut Exarg)->(),output::reovim_spell_output_ex_dump(e,&reovim_spell_output_host));

direct!(reovim_spell_option_language_direct,(w:*mut c_void)->*const u8,language::reovim_spell_language_parse_direct(w));
direct!(reovim_spell_option_direct,()->*const u8,language::reovim_spell_language_option(&reovim_spell_language_host));
direct_export!(reovim_spell_compile_cap_direct,(s:*mut c_void)->*const u8,language::reovim_spell_language_compile(s,&reovim_spell_language_host));
direct!(reovim_spell_reload_direct,()->(),dictionary::reovim_spell_dictionary_reload(&reovim_spell_dictionary_host));
direct!(reovim_spell_window_direct,(w:*mut c_void)->bool,characters::reovim_spell_check_window(w,&reovim_spell_character_host));
direct_export!(reovim_spell_table_init_direct,()->(),characters::reovim_spell_table_init(&reovim_spell_character_host));

direct_export!(reovim_spell_need_cap_direct,(w:*mut c_void,n:i32,c:i32)->bool,navigation::reovim_spell_navigation_cap(w,n,c,&reovim_spell_navigation_host));
direct_export!(reovim_spell_cat_line_direct,(b:*mut u8,l:*mut u8,n:i32)->(),characters::reovim_spell_cat_line(b,l,n,&reovim_spell_character_host));
direct!(reovim_spell_expand_direct,(n:i32,p:*mut u8,m:*mut *mut *mut u8)->i32,navigation::reovim_spell_navigation_expand(n,p,m,&reovim_spell_navigation_host));
direct_export!(reovim_spell_soundfold_direct,(w:*const u8)->*mut u8,phonetic::reovim_spell_phonetic_eval(w,&reovim_spell_dictionary_host));

direct!(reovim_spell_valid_file_direct,(p:*const u8)->bool,characters::reovim_spell_valid_file(p,&reovim_spell_character_host));
direct!(reovim_spell_valid_language_direct,(p:*const u8)->bool,characters::reovim_spell_valid_language(p,&reovim_spell_character_host));

direct!(reovim_spell_file_load_direct,(f:*mut u8,l:*mut u8,p:*mut super::models::Slang,s:bool)->*mut super::models::Slang,file_read::reovim_spell_file_load(f,l,p,s,&reovim_spell_file_read_host));
