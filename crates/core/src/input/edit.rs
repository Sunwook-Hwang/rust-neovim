//! Replace-stack ownership, replay text and literal input use the Rust input kernels.
use crate::{decoration::ApiString, value::mbyte::Position};
use core::{ffi::c_void, ptr};
pub(crate) const PROMPT_TEXT_OFFSET: usize = 11176;
pub(crate) const PROMPT_START_OFFSET: usize = 11224;
pub(crate) const BYTE_LIMIT: usize = 21;
pub(crate) const ZERO_KEY: i32 = -22783;
pub type EditHost = u8;
pub(crate) mod edit_hf {
    use super::cursor;
    use crate::decoration::ApiString;

    #[inline(always)]
    pub(crate) fn buffers() -> *const crate::input::buffer::BufferHost {
        (&raw const crate::input::buffer::retired::reovim_input_buffer_host).cast()
    }
    #[inline(always)]
    pub(crate) fn mbyte() -> *const crate::value::mbyte::MbyteHost {
        (&raw const crate::value::mbyte::retired::reovim_mbyte_host).cast()
    }
    #[inline(always)]
    pub(crate) fn allocation() -> *const crate::allocation::AllocationHost {
        (&raw const crate::foundations::memory_retired::reovim_allocation_host).cast()
    }
    #[inline(always)]
    pub(crate) fn stack() -> *mut crate::storage::updates::Vector<u8> {
        (&raw mut super::retired::replace_stack).cast()
    }
    #[inline(always)]
    pub(crate) fn offset() -> *const i32 {
        (&raw const crate::startup::globals_retired::replace_offset).cast()
    }
    #[inline(always)]
    pub(crate) fn last() -> *mut ApiString {
        (&raw mut super::retired::last_insert).cast()
    }
    #[inline(always)]
    pub(crate) fn skip() -> *mut i32 {
        (&raw mut super::retired::last_insert_skip).cast()
    }
    #[inline(always)]
    pub(crate) fn cindent() -> *mut bool {
        (&raw mut super::retired::can_cindent).cast()
    }
    #[inline(always)]
    pub(crate) fn need_undo() -> *const bool {
        (&raw const super::retired::ins_need_undo).cast()
    }
    #[inline(always)]
    pub(crate) fn changes() -> *const crate::storage::change::ChangeHost {
        (&raw const crate::storage::change::retired::reovim_storage_change_host).cast()
    }
    #[inline(always)]
    pub(crate) fn keycodes() -> [i32; 3] {
        [128, 254, 88]
    }
    #[inline(always)]
    pub(crate) unsafe fn show_command(character: i32) -> bool {
        unsafe {
            crate::value::normal_mode::showcmd::reovim_add_to_showcmd(
                character,
                crate::host_tables::normal_mode(),
            )
        }
    }
    #[inline(always)]
    pub(crate) unsafe fn insert_bytes(text: *mut u8, length: usize) {
        unsafe { crate::storage::change::reovim_change_insert_bytes(text, length, changes()) }
    }
    #[inline(always)]
    pub(crate) unsafe fn decrement() -> i32 {
        unsafe {
            crate::storage::memline::reovim_ml_decrement(
                cursor(&super::retired::reovim_edit_host),
                (*changes()).memline(),
            )
        }
    }
}

macro_rules! export {
 ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Input state, buffer offsets and ownership obey the Native insert-mode contract.
 #[unsafe(no_mangle)]
 pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const EditHost)->$ret{unsafe{let $h=&*host;let _=$h;$body}}
 };
}
unsafe fn cursor(_h: &EditHost) -> *mut Position {
    unsafe {
        let _b = &*edit_hf::buffers();
        (*crate::input::buffer::buffer_hf::current_window())
            .cast::<u8>()
            .add(crate::input::buffer::WINDOW_CURSOR)
            .cast()
    }
}
pub(crate) use crate::value::expression::evaluator::retired::hosts::reovim_expression_host;
// Rust definitions of the C symbols this module calls (formerly `extern` declarations).
pub(crate) use crate::event::libuv_proc::retired::{
    reovim_event_runtime_host, reovim_rstream_host,
};
pub(crate) use crate::fold::retired::{reovim_fold_mutation_host, reovim_fold_query_host};
use crate::value::mbyte::retired::reovim_input_unicode_raw_property;

#[inline]
pub(crate) fn pack_unicode_property(raw: u32) -> u32 {
    (raw & 7) | (u32::from(crate::grapheme::reovim_prop_is_emojilike((raw >> 8) as i32)) << 3)
}
/// # Safety
/// Native utf8proc supplies the pinned width/ambiguous/boundclass bitfield encoding.
pub unsafe extern "C" fn reovim_input_unicode_property(character: i32) -> u32 {
    unsafe { pack_unicode_property(reovim_input_unicode_raw_property(character)) }
}

pub(crate) unsafe fn messages(_h: &EditHost) -> *const crate::message::Host {
    unsafe { (*crate::input::buffer::buffer_hf::input()).messages }
}

unsafe fn buffer(_h: &EditHost) -> *mut u8 {
    unsafe { *(*crate::input::buffer::buffer_hf::state()).buffer as *mut u8 }
}

export!(reovim_replace_push,(text:*const u8,length:usize)->(),h,{let v=&mut *edit_hf::stack();let offset=*edit_hf::offset() as usize;if v.size<offset{return;}let needed=v.size+length;if v.capacity<needed{let mut capacity=needed.wrapping_sub(1);for shift in [1,2,4,8,16]{capacity|=capacity>>shift;}capacity=capacity.wrapping_add(1);v.capacity=capacity;v.items=crate::allocation::reovim_xrealloc(v.items.cast(),capacity,edit_hf::allocation()).cast();}let p=v.items.add(v.size-offset);if offset!=0{ptr::copy(p,p.add(length),offset);}ptr::copy_nonoverlapping(text,p,length);v.size+=length;});
export!(reovim_replace_push_nul,()->(),h,{reovim_replace_push(c"".as_ptr().cast(),1,h);});
export!(reovim_replace_pop_if_nul,()->i32,h,{let v=&mut *edit_hf::stack();let ch=if v.size==0{-1}else{*v.items.add(v.size-1) as i32};if ch==0{v.size-=1;}ch});
export!(reovim_replace_join,(offset:i32)->(),h,{let mut offset=offset;let v=&mut *edit_hf::stack();let mut i=v.size;while i>0{i-=1;if *v.items.add(i)==0{let old=offset;offset=offset.wrapping_sub(1);if old<=0{v.size-=1;if i<v.size{ptr::copy(v.items.add(i+1),v.items.add(i),v.size-i);}return;}}}});
export!(reovim_mb_replace_pop_ins,()->(),h,{let v=&mut *edit_hf::stack();let length=crate::value::mbyte::reovim_utf_head_off(v.items,v.items.add(v.size-1),edit_hf::mbyte()) as usize+1;v.size-=length;edit_hf::insert_bytes(v.items.add(v.size),length);});
export!(reovim_replace_pop_ins,()->(),h,{let mode=(*crate::input::buffer::buffer_hf::state()).mode.cast_mut();let old=*mode;*mode=1;while reovim_replace_pop_if_nul(h)>0{reovim_mb_replace_pop_ins(h);edit_hf::decrement();}*mode=old;});
export!(reovim_free_last_insert,()->(),h,{(*crate::input::buffer::buffer_hf::input()).free((*edit_hf::last()).data.cast());*edit_hf::last()=ApiString{data:ptr::null_mut(),size:0};});
export!(reovim_get_last_insert,()->ApiString,h,{let last=*edit_hf::last();if last.data.is_null(){ApiString{data:ptr::null_mut(),size:0}}else{ApiString{data:last.data.add(*edit_hf::skip() as usize),size:last.size-*edit_hf::skip() as usize}}});
export!(reovim_get_last_insert_save,()->*mut u8,h,{let insert=reovim_get_last_insert(h);if insert.data.is_null(){return ptr::null_mut();}let copy=crate::allocation::reovim_xmemdupz(insert.data.cast(),insert.size,edit_hf::allocation()).cast::<u8>();if insert.size>0&&*copy.add(insert.size-1)==27{*copy.add(insert.size-1)=0;}copy});
export!(reovim_set_last_insert,(character:i32)->(),h,{crate::allocation::reovim_xfree((*edit_hf::last()).data.cast(),edit_hf::allocation());(*edit_hf::last()).data=crate::allocation::reovim_xmalloc(BYTE_LIMIT*3+5,edit_hf::allocation()).cast();let mut p=(*edit_hf::last()).data;if character<32||character==127{*p=22;p=p.add(1);}
let keycodes=edit_hf::keycodes();if (0..128).contains(&character)&&character!=keycodes[0]{*p=character as u8;p=p.add(1);}else{p=crate::text_unicode::reovim_text_add_keychar(character,p,keycodes[0],keycodes[1],keycodes[2]);}*p=27;p=p.add(1);*p=0;(*edit_hf::last()).size=p.offset_from((*edit_hf::last()).data) as usize;*edit_hf::skip()=0;});
export!(reovim_get_can_cindent,()->bool,h,{*edit_hf::cindent()});
export!(reovim_set_can_cindent,(value:bool)->(),h,{*edit_hf::cindent()=value});
export!(reovim_ins_need_undo_get,()->bool,h,{*edit_hf::need_undo()});
export!(reovim_buf_prompt_text,(buf:*const c_void)->*mut u8,h,{let text=*buf.cast::<u8>().add(PROMPT_TEXT_OFFSET).cast::<*mut u8>();if text.is_null(){c"% ".as_ptr().cast_mut().cast()}else{text}});
export!(reovim_prompt_text,()->*mut u8,h,{reovim_buf_prompt_text(buffer(h).cast(),h)});
export!(reovim_prompt_curpos_editable,()->bool,h,{let p=&*buffer(h).add(PROMPT_START_OFFSET).cast::<Position>();let c=&*cursor(h);c.line>p.line||(c.line==p.line&&c.col>=p.col)});
export!(reovim_truncate_spaces,(text:*mut u8,length:usize)->(),h,{let mut index=(length as i32).wrapping_sub(1);while index>=0&&matches!(*text.add(index as usize),b' '|b'\t'){if *(*crate::input::buffer::buffer_hf::state()).mode&0x100!=0{reovim_replace_join(0,h);}index-=1;}*text.add((index+1)as usize)=0;});
export!(reovim_redo_literal,(character:i32)->(),h,{if (48..=57).contains(&character){let text=[b'0',b'0'+(character/10) as u8,b'0'+(character%10) as u8,0];super::buffer::reovim_AppendToRedobuff(text.as_ptr(),edit_hf::buffers());}else{super::buffer::reovim_AppendCharToRedobuff(character,edit_hf::buffers());}});
export!(reovim_get_literal,(no_simplify:bool)->i32,h,{let b=&*edit_hf::buffers();let state=&*crate::input::buffer::buffer_hf::state();let interrupted=state.interrupted.cast_mut();if *interrupted{return 3;}*crate::input::buffer::buffer_hf::no_mapping()+=1;let mut cc=0i32;let mut count=0;let mut hex=false;let mut octal=false;let mut unicode=0;let mut nc;
loop{nc=super::buffer::reovim_plain_vgetc(b);if !no_simplify{nc=super::buffer::reovim_merge_modifiers(nc,crate::input::buffer::buffer_hf::modifiers().cast_mut(),b);}
if *crate::input::buffer::buffer_hf::modifiers()&!2!=0{break;}
if *state.mode&8==0&&(!(0..=255).contains(&nc)||crate::utf8::lead_length(nc as u8)==1){edit_hf::show_command(nc);}
if matches!(nc,120|88){hex=true;}else if matches!(nc,111|79){octal=true;}else if matches!(nc,117|85){unicode=nc;}else{let digit=if hex||unicode!=0{match nc{48..=57=>nc-48,65..=70=>nc-65+10,97..=102=>nc-97+10,_=>break}}else if octal{if !(48..=55).contains(&nc){break;}nc-48}else{if !(48..=57).contains(&nc){break;}nc-48};cc=cc.wrapping_mul(if hex||unicode!=0{16}else if octal{8}else{10}).wrapping_add(digit);count+=1;}
if cc>255&&unicode==0{cc=255;}nc=0;if (hex&&count>=2)||(!hex&&unicode!=0&&count>=if unicode==117{4}else{8})||(!hex&&unicode==0&&count>=3){break;}}
if count==0{cc=if nc==ZERO_KEY{10}else{nc};nc=0;}
if cc==0{cc=10;}*crate::input::buffer::buffer_hf::no_mapping()-=1;if nc!=0{super::buffer::reovim_vungetc(nc,b);*crate::input::buffer::buffer_hf::modifiers().cast_mut()=0;}*interrupted=false;cc});

pub mod arrow;

pub mod lifecycle;

pub mod movement;

pub mod motion;

pub mod controller;

pub mod text;

pub mod ui;

pub mod escape;

pub mod redraw;

pub mod register;

pub mod machine;

pub mod start;

pub mod dispatch;

pub mod spacing;

pub mod backspace;

pub(crate) mod retired;

pub(crate) unsafe fn viewport(_e: &EditHost) -> *const crate::cursor::viewport::Host {
    unsafe { (*crate::input::buffer::buffer_hf::mouse()).viewport }
}
