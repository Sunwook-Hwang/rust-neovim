//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): the screen builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

funcs_retired::builtin_wrappers!(@typed;
    f_screenattr => super::reovim_f_screenattr,
    f_screenchar => super::reovim_f_screenchar,
    f_screenchars => super::reovim_f_screenchars,
    f_screenstring => super::reovim_f_screenstring,
);
funcs_retired::builtin_wrappers!(@ret;
    f_screencol => super::reovim_f_screencol,
    f_screenrow => super::reovim_f_screenrow,
);
