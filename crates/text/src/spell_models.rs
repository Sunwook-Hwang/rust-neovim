//! Native-compatible dictionary records remain owned in place.
#[repr(C)]
pub struct Slang {
    pub sl_next: *mut Slang,
    pub sl_name: *mut u8,
    pub sl_fname: *mut u8,
    pub sl_add: bool,
    pub sl_fbyts: *mut u8,
    pub sl_fbyts_len: i32,
    pub sl_fidxs: *mut i32,
    pub sl_kbyts: *mut u8,
    pub sl_kidxs: *mut i32,
    pub sl_pbyts: *mut u8,
    pub sl_pidxs: *mut i32,
    pub sl_info: *mut u8,
    pub sl_regions: [u8; 17],
    pub sl_midword: *mut u8,
    pub sl_wordcount: reovim_base::hashtab::HashTable,
    pub sl_compmax: i32,
    pub sl_compminlen: i32,
    pub sl_compsylmax: i32,
    pub sl_compoptions: i32,
    pub sl_comppat: reovim_base::garray::GArray,
    pub sl_compprog: *mut crate::regex_types::Prog,
    pub sl_comprules: *mut u8,
    pub sl_compstartflags: *mut u8,
    pub sl_compallflags: *mut u8,
    pub sl_nobreak: bool,
    pub sl_syllable: *mut u8,
    pub sl_syl_items: reovim_base::garray::GArray,
    pub sl_prefixcnt: i32,
    pub sl_prefprog: *mut *mut crate::regex_types::Prog,
    pub sl_rep: reovim_base::garray::GArray,
    pub sl_rep_first: [i16; 256],
    pub sl_sal: reovim_base::garray::GArray,
    pub sl_sal_first: [i32; 256],
    pub sl_followup: bool,
    pub sl_collapse: bool,
    pub sl_rem_accents: bool,
    pub sl_sofo: bool,
    pub sl_repsal: reovim_base::garray::GArray,
    pub sl_repsal_first: [i16; 256],
    pub sl_nosplitsugs: bool,
    pub sl_nocompoundsugs: bool,
    pub sl_sugtime: i64,
    pub sl_sbyts: *mut u8,
    pub sl_sbyts_len: i32,
    pub sl_sidxs: *mut i32,
    pub sl_sugbuf: *mut core::ffi::c_void,
    pub sl_sugloaded: bool,
    pub sl_has_map: bool,
    pub sl_map_hash: reovim_base::hashtab::HashTable,
    pub sl_map_array: [i32; 256],
    pub sl_sounddone: reovim_base::hashtab::HashTable,
}
#[repr(C)]
pub struct FromTo {
    pub ft_from: *mut u8,
    pub ft_to: *mut u8,
}
#[repr(C)]
pub struct SalItem {
    pub sm_lead: *mut u8,
    pub sm_leadlen: i32,
    pub sm_oneof: *mut u8,
    pub sm_rules: *mut u8,
    pub sm_to: *mut u8,
    pub sm_lead_w: *mut i32,
    pub sm_oneof_w: *mut i32,
    pub sm_to_w: *mut i32,
}
#[repr(C)]
pub struct Language {
    pub lp_slang: *mut Slang,
    pub lp_sallang: *mut Slang,
    pub lp_replang: *mut Slang,
    pub lp_region: i32,
}
#[repr(C)]
pub struct Syllable {
    pub sy_chars: [u8; 30],
    pub sy_len: i32,
}
