//! Steel bindings for `rvim/treesitter` (Chunk G request §4).
//!
//! Exports `module() -> BuiltInModule` with `ts-get-lang`, `ts-language-add`,
//! `ts-start`, and `ts-stop`. Every entry point catches panics so no unwind
//! crosses an `extern "C"` boundary.

use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;

use steel::rerrs::ErrorKind;
use steel::rvals::SteelVector;
use steel::steel_vm::builtin::{Arity, BuiltInModule};
use steel::steel_vm::register_fn::RegisterFn;
use steel::{SteelErr, SteelVal};

use super::{
    foldexpr_in_editor, highlights_in_range, is_active_in_editor, language, start_in_editor,
    stop_in_editor,
};

#[path = "steel_ql.rs"]
mod steel_ql;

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

fn ts_get_lang(ft: String) -> Result<SteelVal, SteelErr> {
    guard(|| match language::get_lang(&ft) {
        Some(lang) => Ok(SteelVal::StringV(lang.into())),
        None => Ok(SteelVal::BoolV(false)),
    })
}

fn ts_language_add(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let lang = match args.first() {
            Some(SteelVal::StringV(s)) => s.to_string(),
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-language-add expects (lang [path])".to_string(),
                ));
            }
        };
        if let Some(SteelVal::StringV(path)) = args.get(1) {
            language::add_parser(&lang, PathBuf::from(path.as_str()));
        } else {
            language::register(&lang, &[lang.as_str()]);
        }
        Ok(SteelVal::BoolV(true))
    })
}

fn ts_start(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let bufnr = match args.first() {
            Some(SteelVal::IntV(n)) => *n as i32,
            None => 0,
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-start expects ([bufnr [lang]])".to_string(),
                ));
            }
        };
        let lang = match args.get(1) {
            Some(SteelVal::StringV(s)) => Some(s.to_string()),
            Some(SteelVal::BoolV(false)) | Some(SteelVal::Void) | None => None,
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-start lang must be a string".to_string(),
                ));
            }
        };
        start_in_editor(bufnr, lang.as_deref())
            .map_err(|e| SteelErr::new(ErrorKind::Generic, e))?;
        Ok(SteelVal::BoolV(true))
    })
}

fn ts_stop(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let bufnr = match args.first() {
            Some(SteelVal::IntV(n)) => *n as i32,
            None => 0,
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-stop expects ([bufnr])".to_string(),
                ));
            }
        };
        Ok(SteelVal::BoolV(stop_in_editor(bufnr)))
    })
}

fn ts_language_register(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let lang = match args.first() {
            Some(SteelVal::StringV(s)) => s.to_string(),
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-language-register expects (lang filetypes)".to_string(),
                ));
            }
        };
        let filetypes: Vec<String> = match args.get(1) {
            Some(SteelVal::StringV(s)) => vec![s.to_string()],
            Some(SteelVal::ListV(list)) => list
                .iter()
                .map(|v| match v {
                    SteelVal::StringV(s) => Ok(s.to_string()),
                    _ => Err(SteelErr::new(
                        ErrorKind::TypeMismatch,
                        "ts-language-register filetypes must be strings".to_string(),
                    )),
                })
                .collect::<Result<Vec<_>, _>>()?,
            Some(SteelVal::VectorV(vec)) => vec
                .iter()
                .map(|v| match v {
                    SteelVal::StringV(s) => Ok(s.to_string()),
                    _ => Err(SteelErr::new(
                        ErrorKind::TypeMismatch,
                        "ts-language-register filetypes must be strings".to_string(),
                    )),
                })
                .collect::<Result<Vec<_>, _>>()?,
            Some(SteelVal::MutableVector(vec)) => vec
                .get()
                .into_iter()
                .map(|v| match v {
                    SteelVal::StringV(s) => Ok(s.to_string()),
                    _ => Err(SteelErr::new(
                        ErrorKind::TypeMismatch,
                        "ts-language-register filetypes must be strings".to_string(),
                    )),
                })
                .collect::<Result<Vec<_>, _>>()?,
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-language-register expects a string or sequence of strings".to_string(),
                ));
            }
        };
        let refs: Vec<&str> = filetypes.iter().map(String::as_str).collect();
        language::register(&lang, &refs);
        Ok(SteelVal::Void)
    })
}

fn ts_language_get_filetypes(lang: String) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let fts = language::get_filetypes(&lang)
            .into_iter()
            .map(|ft| SteelVal::StringV(ft.into()));
        Ok(SteelVal::VectorV(SteelVector::from_iter(fts)))
    })
}

fn ts_active(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let bufnr = match args.first() {
            Some(SteelVal::IntV(n)) => *n as i32,
            None => 0,
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-active? expects ([bufnr])".to_string(),
                ));
            }
        };
        Ok(SteelVal::BoolV(is_active_in_editor(bufnr)))
    })
}

fn ts_highlights_in_range(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let (bufnr, top, bot) = match args {
            [SteelVal::IntV(b), SteelVal::IntV(t), SteelVal::IntV(e)] => {
                (*b as i32, (*t).max(0) as u32, (*e).max(0) as u32)
            }
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-highlights-in-range expects (bufnr top bot)".to_string(),
                ));
            }
        };
        let spans = highlights_in_range(bufnr, top, bot);
        let items = spans.into_iter().map(|s| {
            let hl = format!("@{}", s.capture);
            let conceal = match s.conceal {
                Some(c) => SteelVal::StringV(c.into()),
                None => SteelVal::BoolV(false),
            };
            SteelVal::VectorV(SteelVector::from_iter([
                SteelVal::IntV(s.start_row as isize),
                SteelVal::IntV(s.start_col as isize),
                SteelVal::IntV(s.end_row as isize),
                SteelVal::IntV(s.end_col as isize),
                SteelVal::StringV(hl.into()),
                SteelVal::IntV(s.priority as isize),
                conceal,
            ]))
        });
        Ok(SteelVal::VectorV(SteelVector::from_iter(items)))
    })
}

fn ts_foldexpr(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let lnum = match args.first() {
            Some(SteelVal::IntV(n)) => *n as i64,
            _ => 1,
        };
        let foldminlines = match args.get(1) {
            Some(SteelVal::IntV(n)) => (*n).max(0) as usize,
            _ => 1,
        };
        let foldnestmax = match args.get(2) {
            Some(SteelVal::IntV(n)) => (*n).max(0) as usize,
            _ => 20,
        };
        let ft = match args.get(3) {
            Some(SteelVal::StringV(s)) if !s.is_empty() => Some(s.as_str()),
            _ => None,
        };
        Ok(SteelVal::StringV(
            foldexpr_in_editor(lnum, foldminlines, foldnestmax, ft).into(),
        ))
    })
}

/// Builds the `rvim/treesitter` Steel `BuiltInModule` for registration by Chunk B.
pub(crate) fn module() -> BuiltInModule {
    let mut m = BuiltInModule::new("rvim/treesitter");
    m.register_fn("ts-get-lang", ts_get_lang);
    crate::steel::api::register_reference_fns(
        &mut m,
        &[
            ("ts-language-add", ts_language_add, Arity::Range(1, 2)),
            (
                "ts-language-register",
                ts_language_register,
                Arity::Exact(2),
            ),
        ],
    );
    m.register_fn("ts-language-get-filetypes", ts_language_get_filetypes);
    crate::steel::api::register_reference_fns(
        &mut m,
        &[
            ("ts-start", ts_start, Arity::Range(0, 2)),
            ("ts-stop", ts_stop, Arity::Range(0, 1)),
            ("ts-active?", ts_active, Arity::Range(0, 1)),
            (
                "ts-highlights-in-range",
                ts_highlights_in_range,
                Arity::Exact(3),
            ),
            ("ts-foldexpr", ts_foldexpr, Arity::Range(1, 4)),
        ],
    );
    steel_ql::register(&mut m);
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use steel::steel_vm::engine::Engine;

    #[test]
    fn steel_treesitter_module_roundtrip() {
        let mut vm = Engine::new();
        vm.register_module(module());
        let res = vm
            .run(
                r#"
                (require-builtin rvim/treesitter)
                (ts-language-add "custom_ts_test")
                (list
                  (ts-get-lang "help")
                  (ts-get-lang "custom_ts_test")
                  (ts-start 901 "lua")
                  (ts-stop 901)
                  (ts-stop 901))
                "#,
            )
            .expect("steel treesitter eval failed");
        let last = res.last().expect("result");
        assert_eq!(
            format!("{last:?}"),
            r#"'("vimdoc" "custom_ts_test" #true #true #false)"#
        );
    }
}
