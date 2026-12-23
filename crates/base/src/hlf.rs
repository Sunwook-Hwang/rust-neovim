//! Builtin highlight ids (`hlf_T` of highlight_defs.h) that message listings pass to the
//! message layer. One definition per id: a crate-local copy with a wrong number still
//! compiles and silently draws another group.

/// Directory names and the text column of listings (`Directory`).
pub const HLF_D: i32 = 5;
/// Line numbers (`LineNr`).
pub const HLF_N: i32 = 12;
/// Listing titles (`Title`).
pub const HLF_T: i32 = 23;
/// Number of builtin ids; the spell checker's "no error found" value.
pub const HLF_COUNT: i32 = 76;
