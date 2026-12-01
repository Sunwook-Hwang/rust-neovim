//! The lazy `rvim/*` builtin modules keep the same names and exports: every module the
//! resolver lists builds, exports exactly the functions in `lazy_builtin_module_set.txt`
//! (name, arity, const flag), and an unknown name resolves to nothing.

use steel::steel_vm::engine::ModuleResolver;

use super::RvimLazyModuleResolver;

const WANT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/steel/lazy_builtin_module_set.txt"
));

fn fingerprint() -> String {
    let resolver = RvimLazyModuleResolver;
    let mut out = String::new();
    for name in resolver.names() {
        let module = resolver
            .resolve(&name)
            .unwrap_or_else(|| panic!("listed module {name} does not resolve"));
        assert_eq!(&*module.name(), name, "module built under another name");
        let mut exports = module.names();
        exports.sort();
        out.push_str(&format!("{name} {}\n", exports.len()));
        for export in exports {
            match module.search_by_name(&export) {
                Some(meta) => out.push_str(&format!(
                    "  {export} {:?} const={}\n",
                    meta.arity, meta.is_const
                )),
                None => out.push_str(&format!("  {export} value\n")),
            }
        }
    }
    out
}

#[test]
fn lazy_builtin_module_set_is_unchanged() {
    let got = fingerprint();
    if got != WANT {
        let path = std::env::temp_dir().join("lazy_builtin_module_set.actual.txt");
        let _ = std::fs::write(&path, &got);
        panic!(
            "lazy builtin module set changed; actual written to {}",
            path.display()
        );
    }
    let resolver = RvimLazyModuleResolver;
    assert!(resolver.resolve("rvim/no-such-module").is_none());
    assert!(resolver.resolve("rvim/api ").is_none());
    assert!(resolver.resolve("").is_none());
}
