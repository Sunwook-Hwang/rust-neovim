//! Steel bindings for Tree-sitter language inspection and runtime queries.
//!
//! Registers `ts-language-version`, `ts-minimum-language-version`,
//! and the query operations in the `rvim/treesitter` builtin module.

use std::ffi::CStr;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;

use steel::gc::Gc;
use steel::rerrs::ErrorKind;
use steel::rvals::{IntoSteelVal, SteelHashMap, SteelVal};
use steel::steel_vm::builtin::{Arity, BuiltInModule};
use steel::{SteelErr, SteelVal as Val};

use super::language;
#[cfg(not(test))]
use crate::ffi::treesitter::{
    ts_language_abi_version, ts_language_field_count, ts_language_field_name_for_id,
    ts_language_is_wasm, ts_language_metadata, ts_language_state_count, ts_language_subtypes,
    ts_language_supertypes, ts_language_symbol_count, ts_language_symbol_name,
    ts_language_symbol_type, ts_query_delete, ts_query_new,
};

const TREE_SITTER_MIN_COMPATIBLE_LANGUAGE_VERSION: isize = 13;
const TREE_SITTER_LANGUAGE_VERSION: isize = 15;

fn guard<T, F: FnOnce() -> Result<T, SteelErr>>(f: F) -> Result<T, SteelErr> {
    match panic::catch_unwind(AssertUnwindSafe(f)) {
        Ok(res) => res,
        Err(payload) => {
            let msg = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                .unwrap_or("panic in rvim/treesitter builtin");
            Err(SteelErr::new(ErrorKind::Generic, msg.to_string()))
        }
    }
}

fn make_map(entries: Vec<(SteelVal, SteelVal)>) -> SteelVal {
    SteelVal::HashMapV(SteelHashMap::from(Gc::new(entries.into_iter().collect())))
}

fn ts_language_version(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    Ok(SteelVal::IntV(TREE_SITTER_LANGUAGE_VERSION))
}

fn ts_minimum_language_version(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    Ok(SteelVal::IntV(TREE_SITTER_MIN_COMPATIBLE_LANGUAGE_VERSION))
}

#[cfg(not(test))]
fn load_lang_ptr(lang: &str) -> Result<*const core::ffi::c_void, String> {
    super::super::editor::load_ts_language(lang)
}

#[cfg(test)]
fn load_lang_ptr(lang: &str) -> Result<*const core::ffi::c_void, String> {
    Err(format!("no Tree-sitter parser found for language '{lang}'"))
}

fn ts_language_require(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let lang = match args.first() {
            Some(Val::StringV(s)) => s.to_string(),
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-language-require expects (lang [path [silent [symbol-name]]])".to_string(),
                ));
            }
        };
        if let Some(Val::StringV(path)) = args.get(1) {
            language::add_parser(&lang, PathBuf::from(path.as_str()));
        }
        let silent = matches!(args.get(2), Some(Val::BoolV(true)));
        match load_lang_ptr(&lang) {
            Ok(_) => Ok(Val::BoolV(true)),
            Err(err) => {
                if silent {
                    Ok(Val::BoolV(false))
                } else {
                    Err(SteelErr::new(ErrorKind::Generic, err))
                }
            }
        }
    })
}

#[cfg(not(test))]
fn ts_language_inspect(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let lang = match args.first() {
            Some(Val::StringV(s)) => s.to_string(),
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-language-inspect expects (lang)".to_string(),
                ));
            }
        };
        let ts_lang = load_lang_ptr(&lang).map_err(|e| SteelErr::new(ErrorKind::Generic, e))?;

        // SAFETY: `ts_lang` is a valid resident `TSLanguage *` returned by `load_ts_language`.
        // All Tree-sitter language metadata pointers are static for the loaded grammar library.
        unsafe {
            let symbol_count = ts_language_symbol_count(ts_lang);
            let mut symbols = Vec::with_capacity(symbol_count as usize);
            for i in 0..symbol_count {
                let kind = ts_language_symbol_type(ts_lang, i as u16);
                // Skip TSSymbolTypeAuxiliary (3); keep Regular (0), Anonymous (1), Supertype (2).
                if kind == 3 {
                    continue;
                }
                let name_ptr = ts_language_symbol_name(ts_lang, i as u16);
                if name_ptr.is_null() {
                    continue;
                }
                let name = CStr::from_ptr(name_ptr.cast())
                    .to_string_lossy()
                    .into_owned();
                let named = kind != 1;
                let key = if named { name } else { format!("\"{name}\"") };
                symbols.push((Val::StringV(key.into()), Val::BoolV(named)));
            }

            let field_count = ts_language_field_count(ts_lang);
            let mut fields = Vec::with_capacity(field_count as usize);
            for i in 1..=field_count {
                let ptr = ts_language_field_name_for_id(ts_lang, i as u16);
                if !ptr.is_null() {
                    let name = CStr::from_ptr(ptr.cast()).to_string_lossy().into_owned();
                    fields.push(Val::StringV(name.into()));
                }
            }

            let is_wasm = ts_language_is_wasm(ts_lang);
            let abi_version = ts_language_abi_version(ts_lang) as isize;
            let state_count = ts_language_state_count(ts_lang) as isize;

            let mut supertype_entries = Vec::new();
            let mut st_len: u32 = 0;
            let st_ptr = ts_language_supertypes(ts_lang, &mut st_len);
            if !st_ptr.is_null() {
                for i in 0..st_len as usize {
                    let sym = *st_ptr.add(i);
                    let mut sub_len: u32 = 0;
                    let sub_ptr = ts_language_subtypes(ts_lang, sym, &mut sub_len);
                    let mut subs = Vec::with_capacity(sub_len as usize);
                    if !sub_ptr.is_null() {
                        for j in 0..sub_len as usize {
                            let sub_sym = *sub_ptr.add(j);
                            let sub_name = ts_language_symbol_name(ts_lang, sub_sym);
                            if !sub_name.is_null() {
                                subs.push(Val::StringV(
                                    CStr::from_ptr(sub_name.cast())
                                        .to_string_lossy()
                                        .into_owned()
                                        .into(),
                                ));
                            }
                        }
                    }
                    let st_name = ts_language_symbol_name(ts_lang, sym);
                    if !st_name.is_null() {
                        let key = CStr::from_ptr(st_name.cast())
                            .to_string_lossy()
                            .into_owned();
                        supertype_entries.push((Val::StringV(key.into()), subs.into_steelval()?));
                    }
                }
            }

            let mut out = vec![
                (Val::StringV("symbols".into()), make_map(symbols)),
                (Val::StringV("fields".into()), fields.into_steelval()?),
                (Val::StringV("_wasm".into()), Val::BoolV(is_wasm)),
                (Val::StringV("abi_version".into()), Val::IntV(abi_version)),
                (Val::StringV("state_count".into()), Val::IntV(state_count)),
                (
                    Val::StringV("supertypes".into()),
                    make_map(supertype_entries),
                ),
            ];

            let meta_ptr = ts_language_metadata(ts_lang);
            if !meta_ptr.is_null() {
                let meta = &*meta_ptr;
                let meta_map = make_map(vec![
                    (
                        Val::StringV("major_version".into()),
                        Val::IntV(meta.major as isize),
                    ),
                    (
                        Val::StringV("minor_version".into()),
                        Val::IntV(meta.minor as isize),
                    ),
                    (
                        Val::StringV("patch_version".into()),
                        Val::IntV(meta.patch as isize),
                    ),
                ]);
                out.push((Val::StringV("metadata".into()), meta_map));
            }

            Ok(make_map(out))
        }
    })
}

#[cfg(test)]
fn ts_language_inspect(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    Err(SteelErr::new(
        ErrorKind::Generic,
        "ts-language-inspect unavailable in unit tests".to_string(),
    ))
}

#[cfg(not(test))]
fn query_error_name(source: &str, offset: usize, kind: i32) -> Option<&str> {
    let suffix = source.get(offset..)?;
    if kind == 2 && offset > 0 && source.as_bytes()[offset - 1] == b'"' {
        let mut escaped = false;
        let end = suffix.bytes().position(|byte| {
            let closing_quote = byte == b'"' && !escaped;
            escaped = byte == b'\\' && !escaped;
            closing_quote
        });
        return Some(&suffix[..end.unwrap_or(suffix.len())]);
    }
    suffix
        .split(|ch: char| !ch.is_ascii_alphanumeric() && !matches!(ch, '_' | '-' | '.'))
        .next()
}

#[cfg(not(test))]
fn ts_query_parse_check(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let lang = match args.first() {
            Some(Val::StringV(s)) => s.to_string(),
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-query-parse-check expects (lang query-text)".to_string(),
                ));
            }
        };
        let query_text = match args.get(1) {
            Some(Val::StringV(s)) => s.to_string(),
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-query-parse-check expects (lang query-text)".to_string(),
                ));
            }
        };
        let ts_lang = load_lang_ptr(&lang).map_err(|e| SteelErr::new(ErrorKind::Generic, e))?;
        let mut offset: u32 = 0;
        let mut kind: i32 = 0;
        // SAFETY: `ts_lang` is a valid `TSLanguage *`, `query_text` bytes are valid for its length,
        // and any non-null query returned by `ts_query_new` is freed immediately via `ts_query_delete`.
        let q = unsafe {
            ts_query_new(
                ts_lang,
                query_text.as_ptr(),
                query_text.len() as u32,
                &mut offset,
                &mut kind,
            )
        };
        if !q.is_null() {
            // SAFETY: `q` was just allocated by `ts_query_new` and is non-null.
            unsafe { ts_query_delete(q) };
            return Ok(Val::BoolV(true));
        }
        let kind_name = match kind {
            1 => "Invalid syntax",
            2 => "Invalid node type",
            3 => "Invalid field name",
            4 => "Invalid capture name",
            5 => "Impossible pattern",
            6 => "Language error",
            _ => "Query error",
        };
        let name = match kind {
            2..=4 => query_error_name(&query_text, offset as usize, kind),
            _ => None,
        };
        let message = match name {
            Some(name) => format!("{kind_name} \"{name}\""),
            None => kind_name.to_string(),
        };
        Ok(make_map(vec![
            (Val::StringV("offset".into()), Val::IntV(offset as isize)),
            (Val::StringV("kind".into()), Val::IntV(kind as isize)),
            (
                Val::StringV("byte-length".into()),
                Val::IntV(name.map_or(0, str::len) as isize),
            ),
            (Val::StringV("message".into()), Val::StringV(message.into())),
        ]))
    })
}

#[cfg(test)]
fn ts_query_parse_check(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    Ok(Val::BoolV(true))
}

fn query_key<'a>(args: &'a [SteelVal], operation: &str) -> Result<(&'a str, &'a str), SteelErr> {
    match args {
        [Val::StringV(lang), Val::StringV(name), ..] => Ok((lang.as_str(), name.as_str())),
        _ => Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            format!("{operation} expects a language and query name as strings"),
        )),
    }
}

fn ts_query_set(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let (lang, name) = query_key(args, "ts-query-set")?;
        let text = match args.get(2) {
            Some(Val::StringV(text)) => Some(text.as_str()),
            Some(Val::Void | Val::BoolV(false)) => None,
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-query-set expects query text or nil".to_string(),
                ));
            }
        };
        #[cfg(not(test))]
        super::super::editor::set_query_override(lang, name, text);
        #[cfg(test)]
        let _ = (lang, name, text);
        Ok(Val::Void)
    })
}

fn ts_query_captures(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let (lang, name) = query_key(args, "ts-query-captures")?;
        #[cfg(not(test))]
        {
            match super::super::editor::query_captures(lang, name)
                .map_err(|message| SteelErr::new(ErrorKind::Generic, message))?
            {
                Some(captures) => captures.into_steelval(),
                None => Ok(Val::BoolV(false)),
            }
        }
        #[cfg(test)]
        {
            let _ = (lang, name);
            Ok(Val::BoolV(false))
        }
    })
}

pub(super) fn register(m: &mut BuiltInModule) {
    crate::steel::api::register_reference_fns(
        m,
        &[
            ("ts-language-version", ts_language_version, Arity::Exact(0)),
            (
                "ts-minimum-language-version",
                ts_minimum_language_version,
                Arity::Exact(0),
            ),
            ("ts-language-inspect", ts_language_inspect, Arity::Exact(1)),
            (
                "ts-language-require",
                ts_language_require,
                Arity::Range(1, 4),
            ),
            ("ts-query-captures", ts_query_captures, Arity::Exact(2)),
            (
                "ts-query-parse-check",
                ts_query_parse_check,
                Arity::Exact(2),
            ),
            ("ts-query-set", ts_query_set, Arity::Exact(3)),
        ],
    );
}
