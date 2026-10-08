//! Host callbacks enter the existing Rust fold owners without C relay wrappers.
use super::*;
unsafe extern "C" {
    static reovim_fold_mutation_host: MutationHost;
    static reovim_fold_marker_host: MarkerHost;
    static reovim_fold_engine_host: engine::EngineHost;
}
macro_rules! native {($name:ident,($($arg:ident:$ty:ty),*),$body:block)=>{
/// # Safety
/// Native arguments and the canonical Native host storage remain live during the callback.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty),*){unsafe{$body}}
};}
native!(reovim_fold_native_update,(window:*mut c_void,top:i32,bottom:i32),{update_folds(&reovim_fold_mutation_host,window,top,bottom)});
native!(reovim_fold_native_create_markers,(window:*mut c_void,start:Position,end:Position),{create_markers(&reovim_fold_marker_host,window,start,end)});
native!(reovim_fold_native_parse_markers,(window:*mut c_void),{parse_markers(&reovim_fold_marker_host,window)});
native!(reovim_fold_native_delete_markers,(window:*mut c_void,fold:*mut Fold,recursive:bool,offset:i32),{delete_markers(&reovim_fold_marker_host,window,fold,recursive,offset)});
native!(reovim_fold_native_engine,(window:*mut c_void,top:i32,bottom:i32),{engine::reovim_fold_engine_update(window,top,bottom,&reovim_fold_engine_host)});
