//! Pattern slots and incremental highlights retain their canonical Native storage.
use super::{Pattern, SearchHost};
use core::{ffi::c_void, ptr};
unsafe extern "C" {
    fn strnlen(text: *const core::ffi::c_char, limit: usize) -> usize;
}
#[repr(C)]
pub struct StateHost {
    pub search: *const SearchHost,
    pub saved_endcol: *mut i32,
    pub saved_lines: *mut i32,
    pub set_forward: unsafe extern "C" fn(bool),
    pub line_capacity: usize,
}
macro_rules! export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$s:ident,$body:block)=>{
 /// # Safety
 /// Host addresses and inputs obey the canonical Native slot and ownership contracts.
 pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const StateHost)->$ret{unsafe{let $h=&*host;let $s=&*$h.search;$body}}
 };
}
macro_rules! export_abi {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$s:ident,$body:block)=>{
 /// # Safety
 /// Host addresses and inputs obey the canonical Native slot and ownership contracts.
 #[unsafe(no_mangle)] pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const StateHost)->$ret{unsafe{let $h=&*host;let $s=&*$h.search;$body}}
 };
}
export!(reovim_search_get_compiled,()->*mut u8,_h,s,{*s.pattern});
export!(reovim_search_free_pattern,(pat:*mut Pattern)->(),_h,s,{super::free_pattern(s,pat)});
export!(reovim_search_free_patterns,()->(),_h,s,{
    for i in 0..2 {super::free_pattern(s,s.patterns.add(i));}
    ptr::write_bytes(s.patterns,0,2);
    ((*s.values).free)((*s.pattern).cast());
    *s.pattern=ptr::null_mut();*s.pattern_len=0;
});
export!(reovim_search_save_incremental,()->(),h,s,{*h.saved_endcol= *s.match_endcol;*h.saved_lines= *s.match_lines;});
export!(reovim_search_restore_incremental,()->(),h,s,{*s.match_endcol= *h.saved_endcol;*s.match_lines= *h.saved_lines;});
export!(reovim_search_last_pattern,()->*mut u8,_h,s,{(*s.patterns).pattern});
export!(reovim_search_last_pattern_len,()->usize,_h,s,{(*s.patterns).len});
export!(reovim_search_ignorecase,(pat:*mut u8)->i32,_h,s,{super::ignorecase_opt(s,pat,*s.ignorecase,*s.smartcase)});
export!(reovim_search_last_character,()->*const u8,_h,s,{s.char_bytes});
export!(reovim_search_character_forward,()->i32,_h,s,{i32::from(*s.last_direction==1)});
export!(reovim_search_character_until,()->i32,_h,s,{i32::from(*s.last_until)});
export!(reovim_search_set_character_direction,(direction:i32)->(),_h,s,{*s.last_direction=direction;});
export!(reovim_search_set_character_until,(until:i32)->(),_h,s,{*s.last_until=until!=0;});
export!(reovim_search_last_used_pattern,()->*mut u8,_h,s,{(*s.patterns.add(*s.last_index as usize)).pattern});
export!(reovim_search_reset_direction,()->(),h,s,{(*s.patterns).offset.dir=b'/';(h.set_forward)(true);});
export!(reovim_search_set_direction,(direction:i32)->(),_h,s,{(*s.patterns).offset.dir=direction as u8;});
export!(reovim_search_set_forward,()->(),h,s,{(h.set_forward)((*s.patterns).offset.dir==b'/');});
export!(reovim_search_find_match_default,(oap:*mut c_void,initial:i32)->*mut crate::value::mbyte::Position,_h,s,{super::findmatchlimit(s,oap,initial,0,0)});
export!(reovim_search_line_white,(line:i32)->bool,_h,s,{
    let mut p=(s.line)(*s.current_buf,line);
    while *p==b' '||*p==b'\t' {p=p.add(1);}
    *p==0
});
export_abi!(reovim_search_copy_line,(line:i32,buffer:*mut u8)->*mut u8,h,s,{
    let source=(s.line)(*s.current_buf,line);
    if h.line_capacity > 0 {
        let copied = strnlen(source.cast(),h.line_capacity - 1);
        ptr::copy_nonoverlapping(source,buffer,copied);
        *buffer.add(copied) = 0;
    }
    buffer
});
export!(reovim_search_get_pattern,(pat:*mut Pattern)->(),_h,s,{ptr::copy(s.patterns,pat,1);});
export!(reovim_search_get_substitute,(pat:*mut Pattern)->(),_h,s,{
    ptr::copy(s.patterns.add(1),pat,1);
    ptr::write_bytes(ptr::addr_of_mut!((*pat).offset),0,1);
});
export!(reovim_search_pattern_timestamp,(substitute:bool)->u64,_h,s,{(*s.patterns.add(usize::from(substitute))).timestamp});
export!(reovim_search_pattern_cleared,(substitute:bool)->bool,_h,s,{(*s.patterns.add(usize::from(substitute))).pattern.is_null()});
export!(reovim_search_set_pattern,(pat:Pattern)->(),h,s,{
    super::free_pattern(s,s.patterns);
    s.patterns.write(pat);
    (h.set_forward)((*s.patterns).offset.dir==b'/');
});
export!(reovim_search_set_substitute,(pat:Pattern)->(),_h,s,{
    super::free_pattern(s,s.patterns.add(1));
    s.patterns.add(1).write(pat);
    ptr::write_bytes(ptr::addr_of_mut!((*s.patterns.add(1)).offset),0,1);
});
export!(reovim_search_set_last_used,(substitute:bool)->(),_h,s,{*s.last_index=i32::from(substitute);});
export!(reovim_search_used_last,()->bool,_h,s,{*s.last_index==0});
crate::foundations::layout!(
    reovim_search_state_layout,
    StateHost {
        search,
        saved_endcol,
        saved_lines,
        set_forward,
        line_capacity
    }
);
crate::foundations::layout!(
    reovim_search_pattern_layout,
    Pattern {
        pattern,
        len,
        magic,
        no_scs,
        timestamp,
        offset,
        additional
    }
);
crate::foundations::layout!(
    reovim_search_offset_layout,
    super::Offset {
        dir,
        line,
        end,
        amount
    }
);
