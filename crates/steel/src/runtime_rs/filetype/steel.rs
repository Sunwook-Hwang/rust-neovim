//! Steel bindings for `rvim/filetype-native`.
//!
//! Exports `module() -> BuiltInModule` with `filetype-add!`, `filetype-match`,
//! and `filetype-known`. Every entry point catches panics so no unwind crosses
//! an `extern "C"` boundary.

use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe};

use steel::rerrs::ErrorKind;
use steel::rvals::SteelVector;
use steel::steel_vm::builtin::BuiltInModule;
use steel::steel_vm::register_fn::RegisterFn;
use steel::{SteelErr, SteelVal};

use super::{
    AddRulesSpec, BufferLines, DefaultFiletypeHost, FiletypeRegistry, UserPatternRule, UserRule,
};

thread_local! {
    static REGISTRY: RefCell<FiletypeRegistry> = RefCell::new(FiletypeRegistry::new());
}

fn guard<T, F: FnOnce() -> Result<T, SteelErr>>(f: F) -> Result<T, SteelErr> {
    match panic::catch_unwind(AssertUnwindSafe(f)) {
        Ok(res) => res,
        Err(payload) => {
            let msg = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                .unwrap_or("panic in rvim/filetype-native builtin");
            Err(SteelErr::new(ErrorKind::Generic, msg.to_string()))
        }
    }
}

fn type_err(msg: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::TypeMismatch, msg.into())
}

fn key_as_str(key: &SteelVal) -> Result<&str, SteelErr> {
    match key {
        SteelVal::StringV(s) | SteelVal::SymbolV(s) => Ok(s.as_str()),
        _ => Err(type_err("filetype map keys must be strings or symbols")),
    }
}

fn is_absent(val: &SteelVal) -> bool {
    matches!(val, SteelVal::Void | SteelVal::BoolV(false))
}

fn steel_seq(val: &SteelVal) -> Option<Vec<SteelVal>> {
    match val {
        SteelVal::ListV(list) => Some(list.iter().cloned().collect()),
        SteelVal::VectorV(vec) => Some(vec.iter().cloned().collect()),
        SteelVal::MutableVector(vec) => Some(vec.get()),
        _ => None,
    }
}

fn parse_rule_and_priority(val: &SteelVal) -> Result<(String, i32), SteelErr> {
    if let SteelVal::StringV(ft) = val {
        return Ok((ft.to_string(), 0));
    }
    let Some(items) = steel_seq(val) else {
        return Err(type_err(
            "filetype rule must be a string or (ft priority) sequence",
        ));
    };
    if items.is_empty() || items.len() > 2 {
        return Err(type_err(
            "filetype rule sequence must be (ft) or (ft priority)",
        ));
    }
    let ft = match &items[0] {
        SteelVal::StringV(s) => s.to_string(),
        _ => return Err(type_err("filetype rule target must be a string")),
    };
    let priority = match items.get(1) {
        None => 0,
        Some(SteelVal::IntV(p)) => {
            i32::try_from(*p).map_err(|_| type_err("filetype priority out of i32 range"))?
        }
        Some(_) => return Err(type_err("filetype rule priority must be an integer")),
    };
    Ok((ft, priority))
}

fn parse_add_spec(val: &SteelVal) -> Result<AddRulesSpec, SteelErr> {
    let SteelVal::HashMapV(entries) = val else {
        return Err(type_err(
            "filetype-add! expects a hash with optional extension/filename/pattern maps",
        ));
    };

    let mut spec = AddRulesSpec::default();
    for (section_key, section_val) in entries.iter() {
        if is_absent(section_val) {
            continue;
        }
        match key_as_str(section_key)? {
            "extension" => {
                let SteelVal::HashMapV(pairs) = section_val else {
                    return Err(type_err("filetype-add! extension must be a hash"));
                };
                for (ext_key, rule_val) in pairs.iter() {
                    let ext = key_as_str(ext_key)?.to_owned();
                    let (ft, _) = parse_rule_and_priority(rule_val)?;
                    spec.extension.push((ext, UserRule::Static(ft)));
                }
            }
            "filename" => {
                let SteelVal::HashMapV(pairs) = section_val else {
                    return Err(type_err("filetype-add! filename must be a hash"));
                };
                for (fname_key, rule_val) in pairs.iter() {
                    let fname = key_as_str(fname_key)?.to_owned();
                    let (ft, _) = parse_rule_and_priority(rule_val)?;
                    spec.filename.push((fname, UserRule::Static(ft)));
                }
            }
            "pattern" => {
                let SteelVal::HashMapV(pairs) = section_val else {
                    return Err(type_err("filetype-add! pattern must be a hash"));
                };
                for (pat_key, rule_val) in pairs.iter() {
                    let pattern = key_as_str(pat_key)?.to_owned();
                    let (ft, priority) = parse_rule_and_priority(rule_val)?;
                    spec.pattern.push(UserPatternRule {
                        pattern,
                        rule: UserRule::Static(ft),
                        priority,
                    });
                }
            }
            _ => {}
        }
    }
    Ok(spec)
}

fn parse_match_args(val: &SteelVal) -> Result<(Option<String>, Option<Vec<String>>), SteelErr> {
    if let SteelVal::StringV(s) = val {
        return Ok((Some(s.to_string()), None));
    }

    let SteelVal::HashMapV(entries) = val else {
        return Err(type_err(
            "filetype-match expects a filename string or an options hash",
        ));
    };

    let mut filename = None;
    let mut contents = None;
    for (k, v) in entries.iter() {
        if is_absent(v) {
            continue;
        }
        match key_as_str(k)? {
            "filename" => match v {
                SteelVal::StringV(s) => filename = Some(s.to_string()),
                _ => return Err(type_err("filetype-match filename must be a string")),
            },
            "contents" => {
                let Some(items) = steel_seq(v) else {
                    return Err(type_err(
                        "filetype-match contents must be a list or vector of strings",
                    ));
                };
                let mut lines = Vec::with_capacity(items.len());
                for item in items {
                    match item {
                        SteelVal::StringV(s) => lines.push(s.to_string()),
                        _ => {
                            return Err(type_err(
                                "filetype-match contents elements must be strings",
                            ));
                        }
                    }
                }
                contents = Some(lines);
            }
            _ => {}
        }
    }
    Ok((filename, contents))
}

fn filetype_add(spec_val: SteelVal) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let spec = parse_add_spec(&spec_val)?;
        REGISTRY.with(|reg| {
            reg.borrow_mut().add_rules(spec, &DefaultFiletypeHost);
        });
        Ok(SteelVal::BoolV(true))
    })
}

fn filetype_match(opts_val: SteelVal) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let (filename, contents) = parse_match_args(&opts_val)?;
        let buf_lines: Option<&dyn BufferLines> = contents.as_ref().map(|c| c as &dyn BufferLines);
        let matched = REGISTRY.with(|reg| {
            reg.borrow()
                .match_filetype(filename.as_deref(), buf_lines, &DefaultFiletypeHost)
        });
        match matched {
            Some(m) => Ok(SteelVal::StringV(m.filetype.into())),
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

fn filetype_match_user(opts_val: SteelVal) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let (filename, contents) = parse_match_args(&opts_val)?;
        let buf_lines: Option<&dyn BufferLines> = contents.as_ref().map(|c| c as &dyn BufferLines);
        let matched = REGISTRY.with(|reg| {
            reg.borrow()
                .match_user_filetype(filename.as_deref(), buf_lines, &DefaultFiletypeHost)
        });
        match matched {
            Some(m) => Ok(SteelVal::StringV(m.filetype.into())),
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

fn filetype_known() -> Result<SteelVal, SteelErr> {
    guard(|| {
        let known = REGISTRY.with(|reg| reg.borrow().known_filetypes(&[]));
        let items = known
            .into_iter()
            .map(|ft| SteelVal::StringV(ft.into()))
            .collect::<Vec<_>>();
        Ok(SteelVal::VectorV(SteelVector::from_iter(items)))
    })
}

/// Match a filetype using the shared Steel/Rust `REGISTRY` (including user rules
/// registered via `(filetype-add! ...)`).
pub(crate) fn match_filetype_shared(
    filename: Option<&str>,
    buf_lines: Option<&dyn BufferLines>,
    host: &dyn super::FiletypeHost,
) -> Option<super::FiletypeMatch> {
    REGISTRY.with(|reg| reg.borrow().match_filetype(filename, buf_lines, host))
}

/// Builds the `rvim/filetype-native` Steel `BuiltInModule`.
pub(crate) fn module() -> BuiltInModule {
    let mut m = BuiltInModule::new("rvim/filetype-native");
    m.register_fn("filetype-add!", filetype_add);
    m.register_fn("filetype-match", filetype_match);
    m.register_fn("filetype-match-native", filetype_match);
    m.register_fn("filetype-match-user", filetype_match_user);
    m.register_fn("filetype-known", filetype_known);
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use steel::steel_vm::engine::Engine;

    fn fresh_vm() -> Engine {
        let mut vm = Engine::new();
        vm.register_module(module());
        vm
    }

    #[test]
    fn steel_filetype_match_builtins_and_shebang() {
        let mut vm = fresh_vm();
        let res = vm
            .run(
                r##"
                (require-builtin rvim/filetype-native)
                (list
                  (filetype-match "src/main.rs")
                  (filetype-match (hash "filename" "Makefile"))
                  (filetype-match (hash 'contents (list "#!/usr/bin/env python3" "print(1)")))
                  (filetype-match (hash "contents" (vector "#!/usr/bin/env python3")))
                  (filetype-match (hash "filename" "no_known_ext.zzzz_unknown_999")))
                "##,
            )
            .expect("steel filetype-match eval failed");
        let last = res.last().expect("result");
        assert_eq!(
            format!("{last:?}"),
            r#"'("rust" "make" "python" "python" #false)"#
        );
    }

    #[test]
    fn steel_filetype_add_extension_filename_and_pattern_priority() {
        let mut vm = fresh_vm();
        let res = vm
            .run(
                r#"
                (require-builtin rvim/filetype-native)
                (define added
                  (filetype-add!
                    (hash "extension" (hash "rvimcustom" "rvim_ext_ft")
                          "filename"  (hash "RvimSpecialFile" "rvim_fname_ft")
                          "pattern"   (hash ".*%.rvimprio" (list "rvim_low_ft" 1)
                                            ".*/high/.*%.rvimprio" (vector "rvim_high_ft" 10)))))
                (list
                  added
                  (filetype-match "foo.rvimcustom")
                  (filetype-match "dir/RvimSpecialFile")
                  (filetype-match "other/a.rvimprio")
                  (filetype-match "dir/high/a.rvimprio"))
                "#,
            )
            .expect("steel filetype-add! eval failed");
        let last = res.last().expect("result");
        assert_eq!(
            format!("{last:?}"),
            r#"'(#true "rvim_ext_ft" "rvim_fname_ft" "rvim_low_ft" "rvim_high_ft")"#
        );
    }

    #[test]
    fn steel_filetype_known_returns_non_empty_vector_with_builtins_and_user() {
        let mut vm = fresh_vm();
        let res = vm
            .run(
                r#"
                (require-builtin rvim/filetype-native)
                (filetype-add! (hash "extension" (hash "rvimknownext" "rvim_known_custom_ft")))
                (define known (filetype-known))
                (define items (vector->list known))
                (list
                  (> (vector-length known) 0)
                  (if (member "rust" items) #t #f)
                  (if (member "rvim_known_custom_ft" items) #t #f))
                "#,
            )
            .expect("steel filetype-known eval failed");
        let last = res.last().expect("result");
        assert_eq!(format!("{last:?}"), "'(#true #true #true)");
    }

    #[test]
    fn steel_filetype_rejects_invalid_arguments() {
        let mut vm = fresh_vm();
        vm.run("(require-builtin rvim/filetype-native)")
            .expect("require-builtin failed");
        assert!(vm.run("(filetype-add! 42)").is_err());
        assert!(vm.run("(filetype-match 42)").is_err());
        assert!(
            vm.run(r#"(filetype-match (hash "contents" (list 123)))"#)
                .is_err()
        );
    }
}
