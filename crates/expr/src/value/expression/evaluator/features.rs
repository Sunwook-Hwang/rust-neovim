//! Feature query dispatch owns lookup and provider state preservation in Rust.
#[allow(unused_imports)]
use self::features_funcs_retired::*;
use super::*;
const PROVIDER: *const provider::ProviderHost = &raw const reovim_provider_host;
const UNIX: bool = cfg!(unix);
const STARTING: *const i32 = starting.get().cast_const().cast();
const STDIN_TTY: *const bool = stdin_isatty.get().cast_const().cast();
const STDOUT_TTY: *const bool = stdout_isatty.get().cast_const().cast();
const WINDOW: *const *mut c_void = curwin.get().cast_const().cast();
const SHELL_ERROR: i32 = 6;

/// # Safety
/// The cache and Lua service are live native main-thread state.
pub unsafe extern "C" fn reovim_has_wsl() -> bool {
    let cache = features_funcs_retired::wsl_cache_ptr();
    unsafe {
        if *cache == -1 {
            *cache = i32::from(features_funcs_retired::reovim_feature_wsl_probe());
        }
        *cache == 1
    }
}

/// Pure Safe Rust `atol`-compatible ASCII decimal parser (leading whitespace, optional sign, digits).
pub fn parse_c_atol_bytes(bytes: &[u8]) -> i64 {
    let trimmed = bytes
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c))
        .map_or(&[][..], |i| &bytes[i..]);
    let (neg, rest) = match trimmed {
        [b'-', tail @ ..] => (true, tail),
        [b'+', tail @ ..] => (false, tail),
        _ => (false, trimmed),
    };
    let mut acc: i64 = 0;
    for &b in rest {
        if !b.is_ascii_digit() {
            break;
        }
        acc = acc.wrapping_mul(10).wrapping_add(i64::from(b - b'0'));
    }
    if neg { acc.wrapping_neg() } else { acc }
}

/// Pure Safe Rust `atoi`-compatible ASCII decimal parser.
pub fn parse_c_atoi_bytes(bytes: &[u8]) -> i32 {
    parse_c_atol_bytes(bytes) as i32
}

/// Parsed `has('patch-X.Y.Z')` or `has('patchN')` query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchQuery {
    Versioned { patch: i32, version: i32 },
    Legacy(i32),
}

/// Pure Safe Rust parser for Vim's `patch-MAJOR.MINOR.PATCH` and `patchN` feature names.
pub fn parse_patch_feature_bytes(name: &[u8]) -> Option<PatchQuery> {
    if name.len() < 6 || !name[..5].eq_ignore_ascii_case(b"patch") {
        return None;
    }
    if name[5] == b'-' && name.len() >= 11 && (b'1'..=b'9').contains(&name[6]) {
        let mut idx = 6usize;
        let mut major: u64 = 0;
        while let Some(&b) = name.get(idx) {
            if !b.is_ascii_digit() {
                break;
            }
            major = major.wrapping_mul(10).wrapping_add(u64::from(b - b'0'));
            idx += 1;
        }
        if name.get(idx) == Some(&b'.')
            && name.get(idx + 1).is_some_and(u8::is_ascii_digit)
            && name.get(idx + 2) == Some(&b'.')
            && name.get(idx + 3).is_some_and(u8::is_ascii_digit)
        {
            let minor = parse_c_atoi_bytes(&name[idx + 1..]);
            let patch = parse_c_atoi_bytes(&name[idx + 3..]);
            return Some(PatchQuery::Versioned {
                patch,
                version: (major as i32).wrapping_mul(100).wrapping_add(minor),
            });
        }
        None
    } else if name[5].is_ascii_digit() {
        Some(PatchQuery::Legacy(parse_c_atoi_bytes(&name[5..])))
    } else {
        None
    }
}

/// Classified `has()` feature query before static table / provider lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatureQuery {
    Patch(Option<PatchQuery>),
    NvimVersion,
    VimStarting,
    TtyIn,
    TtyOut,
    MultiByteEncoding,
    GuiRunning,
    SyntaxItems,
    Wsl,
    LookupTableOrProvider,
}

/// Pure Safe Rust classifier for dynamic `has()` feature queries.
pub fn classify_feature_query_bytes(name: &[u8]) -> FeatureQuery {
    if name.len() >= 5 && name[..5].eq_ignore_ascii_case(b"patch") {
        FeatureQuery::Patch(parse_patch_feature_bytes(name))
    } else if name.len() >= 5 && name[..5].eq_ignore_ascii_case(b"nvim-") {
        FeatureQuery::NvimVersion
    } else if name.eq_ignore_ascii_case(b"vim_starting") {
        FeatureQuery::VimStarting
    } else if name.eq_ignore_ascii_case(b"ttyin") {
        FeatureQuery::TtyIn
    } else if name.eq_ignore_ascii_case(b"ttyout") {
        FeatureQuery::TtyOut
    } else if name.eq_ignore_ascii_case(b"multi_byte_encoding") {
        FeatureQuery::MultiByteEncoding
    } else if name.eq_ignore_ascii_case(b"gui_running") {
        FeatureQuery::GuiRunning
    } else if name.eq_ignore_ascii_case(b"syntax_items") {
        FeatureQuery::SyntaxItems
    } else if name.eq_ignore_ascii_case(b"wsl") {
        FeatureQuery::Wsl
    } else {
        FeatureQuery::LookupTableOrProvider
    }
}

/// Pure Safe Rust lookup against the compiled-in static `has()` feature list.
pub fn has_static_feature_bytes(name: &[u8]) -> bool {
    features_funcs_retired::FEATURES
        .iter()
        .any(|feature| name.eq_ignore_ascii_case(feature.to_bytes()))
}

/// Pure Safe Rust provider alias mapping for `has()` queries.
pub fn provider_feature_alias(name: &[u8], is_unix: bool) -> Option<&'static core::ffi::CStr> {
    if name.eq_ignore_ascii_case(b"clipboard_working")
        || (is_unix && name.eq_ignore_ascii_case(b"unnamedplus"))
    {
        Some(c"clipboard")
    } else if name.eq_ignore_ascii_case(b"pythonx") {
        Some(c"python3")
    } else {
        None
    }
}

/// # Safety
/// Native feature data, values and provider services follow the has() builtin contract.
pub unsafe extern "C" fn reovim_f_has(args: *mut Value, ret: *mut Value) {
    unsafe {
        let mut buf = [0u8; 65];
        let p = crate::value::reovim_tv_get_string_buf_chk(args, buf.as_mut_ptr());
        let name = if p.is_null() {
            crate::value::host::empty()
        } else {
            p
        };
        let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let found = match classify_feature_query_bytes(name_bytes) {
            FeatureQuery::Patch(Some(PatchQuery::Versioned { patch, version })) => {
                funcs_retired::native::has_vim_patch(patch, version)
            }
            FeatureQuery::Patch(Some(PatchQuery::Legacy(patch))) => {
                funcs_retired::native::has_vim_patch(patch, 0)
            }
            FeatureQuery::Patch(None) => false,
            FeatureQuery::NvimVersion => {
                funcs_retired::native::has_nvim_version(name.add(5).cast())
            }
            FeatureQuery::VimStarting => *STARTING != 0,
            FeatureQuery::TtyIn => *STDIN_TTY,
            FeatureQuery::TtyOut => *STDOUT_TTY,
            FeatureQuery::MultiByteEncoding => true,
            FeatureQuery::GuiRunning => funcs_retired::native::ui_gui_attached(),
            FeatureQuery::SyntaxItems => funcs_retired::native::syntax_present(*WINDOW),
            FeatureQuery::Wsl => reovim_has_wsl(),
            FeatureQuery::LookupTableOrProvider => {
                if has_static_feature_bytes(name_bytes) {
                    true
                } else {
                    let shell = ptr::addr_of_mut!(
                        (*crate::value::expression::evaluator::eval_host::variable_slot(
                            SHELL_ERROR
                        ))
                        .value
                    );
                    // Native get_vim_var_nr reads the union during Lua bootstrap, before
                    // all builtin variable type tags have been initialized.
                    let saved = (*shell).data.number as i32;
                    let feature = provider_feature_alias(name_bytes, UNIX)
                        .map_or(name, |alias| alias.as_ptr().cast());
                    let provider_found = provider::reovim_provider_has(PROVIDER, feature, true);
                    (*shell).data.number = i64::from(saved);
                    provider_found
                }
            }
        };
        (*ret).data.number = i64::from(found);
    }
}

#[path = "features_funcs_retired.rs"]
pub(crate) mod features_funcs_retired;
