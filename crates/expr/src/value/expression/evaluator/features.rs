//! Feature query dispatch owns lookup and provider state preservation in Rust.
#[allow(unused_imports)]
use self::features_funcs_retired::*;
use super::*;
const PROVIDER: *const provider::ProviderHost = &raw const reovim_provider_host;
const UNIX: bool = cfg!(unix);
const SHELL_ERROR: i32 = 6;

pub(crate) fn has_wsl() -> bool {
    features_funcs_retired::has_wsl_cached()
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

pub(crate) fn reovim_f_has(args: &mut [Value], ret: &mut Value) {
    let mut buf = [0u8; 65];
    let name = safe_tv::get_string_buf(&args[0], &mut buf).unwrap_or(c"");
    let name_bytes = name.to_bytes();
    let found = match classify_feature_query_bytes(name_bytes) {
        FeatureQuery::Patch(None) => false,
        FeatureQuery::TtyIn => reovim_base::editor_globals::stdin_isatty(),
        FeatureQuery::TtyOut => reovim_base::editor_globals::stdout_isatty(),
        FeatureQuery::MultiByteEncoding => true,
        FeatureQuery::Wsl => has_wsl(),
        FeatureQuery::LookupTableOrProvider if has_static_feature_bytes(name_bytes) => true,
        query => {
            let alias = provider_feature_alias(name_bytes, UNIX);
            let curwin_ptr =
                crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |w| w.as_ptr());
            let name_ptr: *const u8 = name.as_ptr().cast();
            // SAFETY: `name` and `alias` are valid NUL-terminated CStrs and `curwin_ptr` is null or a live `win_T*`.
            unsafe {
                match query {
                    FeatureQuery::Patch(Some(PatchQuery::Versioned { patch, version })) => {
                        funcs_retired::native::has_vim_patch(patch, version)
                    }
                    FeatureQuery::Patch(Some(PatchQuery::Legacy(patch))) => {
                        funcs_retired::native::has_vim_patch(patch, 0)
                    }
                    FeatureQuery::NvimVersion => {
                        funcs_retired::native::has_nvim_version(name_ptr.add(5).cast())
                    }
                    FeatureQuery::VimStarting => reovim_base::editor_globals::starting() != 0,
                    FeatureQuery::GuiRunning => funcs_retired::native::ui_gui_attached(),
                    FeatureQuery::SyntaxItems => funcs_retired::native::syntax_present(curwin_ptr),
                    FeatureQuery::LookupTableOrProvider => {
                        let shell = ptr::addr_of_mut!(
                            (*crate::value::expression::evaluator::eval_host::variable_slot(
                                SHELL_ERROR
                            ))
                            .value
                        );
                        // Native get_vim_var_nr reads the union during Lua bootstrap, before
                        // all builtin variable type tags have been initialized.
                        let saved = (*shell).as_number();
                        let feature = alias.map_or(name_ptr, |a| a.as_ptr().cast());
                        let provider_found = provider::reovim_provider_has(PROVIDER, feature, true);
                        if let Some(status) = saved {
                            (*shell).set_number(i64::from(status as i32));
                        }
                        provider_found
                    }
                    _ => false,
                }
            }
        }
    };
    ValueMut::from_value(ret).set_number(i64::from(found));
}

#[path = "features_funcs_retired.rs"]
pub(crate) mod features_funcs_retired;
