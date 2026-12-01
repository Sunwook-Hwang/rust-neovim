use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;

use super::lua_pat;
use super::options::{FtOptionCache, OptionHost, OptionVal};
use super::{
    AddRulesSpec, BufferEffect, DefaultFiletypeHost, FiletypeHost, FiletypeMatch, FiletypeRegistry,
    GlobalVal, UserPatternRule, UserRule, tables,
};

#[derive(Default)]
struct MockHost {
    globals: HashMap<String, GlobalVal>,
    buf_vars: HashMap<String, GlobalVal>,
    env: HashMap<String, String>,
    shell: String,
    did_ft: bool,
    cwd: String,
    existing_paths: Vec<String>,
    executable_paths: Vec<String>,
    readable_paths: Vec<String>,
    files: HashMap<String, Vec<String>>,
}

impl FiletypeHost for MockHost {
    fn get_global(&self, name: &str) -> Option<GlobalVal> {
        self.globals.get(name).cloned()
    }

    fn get_buf_var(&self, name: &str) -> Option<GlobalVal> {
        self.buf_vars.get(name).cloned()
    }

    fn get_env(&self, name: &str) -> Option<String> {
        self.env.get(name).cloned()
    }

    fn shell_option(&self) -> String {
        self.shell.clone()
    }

    fn did_filetype(&self) -> bool {
        self.did_ft
    }

    fn abspath(&self, path: &str) -> String {
        if path.starts_with('/') || self.cwd.is_empty() {
            path.to_owned()
        } else {
            format!("{}/{}", self.cwd.trim_end_matches('/'), path)
        }
    }

    fn fs_stat_exists(&self, path: &str) -> bool {
        self.existing_paths.iter().any(|p| p == path)
    }

    fn is_executable(&self, path: &str) -> bool {
        self.executable_paths.iter().any(|p| p == path)
    }

    fn is_readable(&self, path: &str) -> bool {
        self.readable_paths.iter().any(|p| p == path)
    }

    fn read_file(&self, path: &str) -> Option<Vec<String>> {
        self.files.get(path).cloned()
    }
}

// ---------------------------------------------------------------------------
// 1. lua_pat tests
// ---------------------------------------------------------------------------

#[test]
fn lua_pat_anchors_and_classes() {
    assert_eq!(lua_pat::find("hello123", "^%a+%d+$"), Some((0, 8)));
    assert_eq!(lua_pat::find("123hello", "^%a+"), None);
    assert_eq!(lua_pat::find("abc_DEF", "%u+"), Some((4, 7)));
    assert_eq!(lua_pat::find("abc_DEF", "%l+"), Some((0, 3)));
    assert_eq!(lua_pat::find("  \t\nfoo", "%S+"), Some((4, 7)));
    assert_eq!(lua_pat::find("deadBEEF!", "%x+"), Some((0, 8)));
    assert_eq!(lua_pat::find("a,b.c", "%p"), Some((1, 2)));
    assert_eq!(lua_pat::find("a\x01b", "%c"), Some((1, 2)));
    assert_eq!(lua_pat::find(" \x07!a", "%g+"), Some((2, 4)));
    assert_eq!(lua_pat::find("abc\0def", "%z"), Some((3, 4)));
    assert_eq!(lua_pat::find("abc123", "%W"), None);
    assert_eq!(lua_pat::find("abc-123", "%W"), Some((3, 4)));
}

#[test]
fn lua_pat_quantifiers_sets_and_captures() {
    // Greedy `*` vs non-greedy `-`
    assert_eq!(
        lua_pat::match_first("a<b>c<d>e", "<.*>"),
        Some("<b>c<d>".to_owned())
    );
    assert_eq!(
        lua_pat::match_first("a<b>c<d>e", "<.->"),
        Some("<b>".to_owned())
    );
    // Optional `?` and `+`
    assert_eq!(
        lua_pat::match_first("color", "colou?r"),
        Some("color".to_owned())
    );
    assert_eq!(
        lua_pat::match_first("colour", "colou?r"),
        Some("colour".to_owned())
    );
    // Sets and negated sets
    assert_eq!(
        lua_pat::match_first("foo.bar.baz", "%.([^.]-)$"),
        Some("baz".to_owned())
    );
    assert_eq!(
        lua_pat::captures("README.md", "README%.(%a+)"),
        Some(vec!["md".to_owned()])
    );
    // Backreference
    assert_eq!(
        lua_pat::match_first("foo=bar 'hello' baz", "(['\"])(.-)%1"),
        Some("'".to_owned())
    );
    assert_eq!(
        lua_pat::captures("foo=bar 'hello' baz", "(['\"])(.-)%1"),
        Some(vec!["'".to_owned(), "hello".to_owned()])
    );
}

#[test]
fn lua_pat_balanced_gsub_and_pesc() {
    assert_eq!(
        lua_pat::match_first("a (b (c) d) e", "%b()"),
        Some("(b (c) d)".to_owned())
    );
    assert_eq!(lua_pat::find("unbalanced (a (b", "%b()"), None);
    assert_eq!(
        lua_pat::find("${XDG_CONFIG_HOME}/git/ignore", "%$%b{}"),
        Some((0, 18))
    );
    assert_eq!(lua_pat::gsub("foo.rs~~~", "~+$", "", Some(1)), "foo.rs");
    assert_eq!(
        lua_pat::gsub("a=1 b=2", "(%a+)=(%d+)", "%2:%1", None),
        "1:a 2:b"
    );
    assert_eq!(
        lua_pat::pesc("/home/a.b+c(d)[e]^$%*?-"),
        "/home/a%.b%+c%(d%)%[e%]%^%$%%%*%?%-"
    );
}

// ---------------------------------------------------------------------------
// 2. options.rs caching & invalidation tests
// ---------------------------------------------------------------------------

struct MockOptionHost {
    autocmd_count: Cell<usize>,
    ftplugins: std::cell::RefCell<Vec<String>>,
    mtimes: std::cell::RefCell<HashMap<String, i128>>,
    vimruntime: Option<String>,
    values: std::cell::RefCell<HashMap<(String, String), OptionVal>>,
    queries: Cell<usize>,
}

impl OptionHost for MockOptionHost {
    fn filetype_autocmd_count(&self) -> usize {
        self.autocmd_count.get()
    }

    fn get_ftplugin_runtime(&self, _patterns: &[String]) -> Vec<String> {
        self.ftplugins.borrow().clone()
    }

    fn vimruntime(&self) -> Option<String> {
        self.vimruntime.clone()
    }

    fn file_mtime_ns(&self, path: &str) -> Option<i128> {
        self.mtimes.borrow().get(path).copied()
    }

    fn get_option_value(&self, option: &str, filetype: &str) -> Option<OptionVal> {
        self.queries.set(self.queries.get() + 1);
        self.values
            .borrow()
            .get(&(filetype.to_owned(), option.to_owned()))
            .cloned()
    }
}

#[test]
fn ft_option_cache_hits_and_invalidates() {
    let host = MockOptionHost {
        autocmd_count: Cell::new(5),
        ftplugins: std::cell::RefCell::new(vec![
            "/usr/share/nvim/runtime/ftplugin/rust.vim".to_owned(),
            "/home/user/.config/nvim/ftplugin/rust.lua".to_owned(),
        ]),
        mtimes: std::cell::RefCell::new(HashMap::from([(
            "/home/user/.config/nvim/ftplugin/rust.lua".to_owned(),
            1000,
        )])),
        vimruntime: Some("/usr/share/nvim/runtime".to_owned()),
        values: std::cell::RefCell::new(HashMap::from([(
            ("rust".to_owned(), "commentstring".to_owned()),
            OptionVal::Str("// %s".to_owned()),
        )])),
        queries: Cell::new(0),
    };

    let mut cache = FtOptionCache::new();
    // Initial miss
    assert_eq!(
        cache.get_option("rust", "commentstring", &host),
        Some(OptionVal::Str("// %s".to_owned()))
    );
    assert_eq!(host.queries.get(), 1);

    // Cache hit (even if VIMRUNTIME file has no mtime)
    assert_eq!(
        cache.get_option("rust", "commentstring", &host),
        Some(OptionVal::Str("// %s".to_owned()))
    );
    assert_eq!(host.queries.get(), 1);

    // Invalidate on FileType autocmd count change
    host.autocmd_count.set(6);
    host.values.borrow_mut().insert(
        ("rust".to_owned(), "commentstring".to_owned()),
        OptionVal::Str("/* %s */".to_owned()),
    );
    assert_eq!(
        cache.get_option("rust", "commentstring", &host),
        Some(OptionVal::Str("/* %s */".to_owned()))
    );
    assert_eq!(host.queries.get(), 2);

    // Invalidate on ftplugin mtime change
    host.mtimes
        .borrow_mut()
        .insert("/home/user/.config/nvim/ftplugin/rust.lua".to_owned(), 2000);
    assert_eq!(
        cache.get_option("rust", "commentstring", &host),
        Some(OptionVal::Str("/* %s */".to_owned()))
    );
    assert_eq!(host.queries.get(), 3);

    // Invalidate when a new user ftplugin file is added
    host.ftplugins
        .borrow_mut()
        .push("/home/user/.config/nvim/ftplugin/rust_extra.lua".to_owned());
    host.mtimes.borrow_mut().insert(
        "/home/user/.config/nvim/ftplugin/rust_extra.lua".to_owned(),
        3000,
    );
    assert_eq!(
        cache.get_option("rust", "commentstring", &host),
        Some(OptionVal::Str("/* %s */".to_owned()))
    );
    assert_eq!(host.queries.get(), 4);

    // Exercise Int / Bool option values and explicit clear()
    host.values.borrow_mut().insert(
        ("rust".to_owned(), "shiftwidth".to_owned()),
        OptionVal::Int(4),
    );
    host.values.borrow_mut().insert(
        ("rust".to_owned(), "expandtab".to_owned()),
        OptionVal::Bool(true),
    );
    assert_eq!(
        cache.get_option("rust", "shiftwidth", &host),
        Some(OptionVal::Int(4))
    );
    assert_eq!(
        cache.get_option("rust", "expandtab", &host),
        Some(OptionVal::Bool(true))
    );
    assert_eq!(host.queries.get(), 6);

    cache.clear();
    assert_eq!(
        cache.get_option("rust", "shiftwidth", &host),
        Some(OptionVal::Int(4))
    );
    assert_eq!(host.queries.get(), 7);
}

// ---------------------------------------------------------------------------
// 3. Built-in tables sanity & 7-step priority ordering
// ---------------------------------------------------------------------------

#[test]
fn generated_tables_are_sorted_and_populated() {
    assert!(tables::EXTENSION_RULES.len() > 1200);
    assert!(tables::FILENAME_RULES.len() > 450);
    assert!(tables::PATTERN_PARENTS.len() >= 20);
    assert!(tables::PATTERN_POS.len() > 350);
    assert!(tables::PATTERN_NEG.len() > 200);

    // Binary search requires strict ascending key order.
    assert!(tables::EXTENSION_RULES.windows(2).all(|w| w[0].0 < w[1].0));
    assert!(tables::FILENAME_RULES.windows(2).all(|w| w[0].0 < w[1].0));

    // PATTERN_POS and PATTERN_NEG must be sorted descending by priority.
    assert!(
        tables::PATTERN_POS
            .windows(2)
            .all(|w| w[0].priority >= w[1].priority && w[0].priority >= 0)
    );
    assert!(
        tables::PATTERN_NEG
            .windows(2)
            .all(|w| w[0].priority >= w[1].priority && w[0].priority < 0)
    );
}

#[test]
fn seven_step_priority_and_add_rules() {
    let mut reg = FiletypeRegistry::new();
    let host = MockHost {
        cwd: "/work".to_owned(),
        ..Default::default()
    };

    // Built-in baseline
    assert_eq!(
        reg.match_filetype(Some("main.rs"), None, &host)
            .map(|m| m.filetype),
        Some("rust".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("/proj/Cargo.toml"), None, &host)
            .map(|m| m.filetype),
        Some("toml".to_owned())
    );

    // Add rules at every priority level
    reg.add_rules(
        AddRulesSpec {
            extension: vec![("custom".to_owned(), UserRule::Static("ext_ft".to_owned()))],
            filename: vec![
                (
                    "/work/exact.custom".to_owned(),
                    UserRule::Static("abspath_ft".to_owned()),
                ),
                (
                    "base.custom".to_owned(),
                    UserRule::Static("basename_ft".to_owned()),
                ),
            ],
            pattern: vec![
                UserPatternRule {
                    pattern: ".*%.custom".to_owned(),
                    rule: UserRule::Static("neg_pat_ft".to_owned()),
                    priority: -5,
                },
                UserPatternRule {
                    pattern: ".*/special/.*%.custom".to_owned(),
                    rule: UserRule::Static("pos_pat_low".to_owned()),
                    priority: 1,
                },
                UserPatternRule {
                    pattern: ".*/special/hi%.custom".to_owned(),
                    rule: UserRule::Static("pos_pat_high".to_owned()),
                    priority: 10,
                },
                UserPatternRule {
                    pattern: ".*README%.(%a+)".to_owned(),
                    rule: UserRule::Fn(Arc::new(|_path, _buf, caps, _host| {
                        caps.first().map(|ext| FiletypeMatch {
                            filetype: format!("readme_{ext}"),
                            effects: Vec::new(),
                            is_fallback: false,
                        })
                    })),
                    priority: 5,
                },
            ],
        },
        &host,
    );

    // Step 1: full path beats basename/pattern/extension
    assert_eq!(
        reg.match_filetype(Some("exact.custom"), None, &host)
            .map(|m| m.filetype),
        Some("abspath_ft".to_owned())
    );
    // Step 2: basename beats pattern_pos/extension
    assert_eq!(
        reg.match_filetype(Some("/other/base.custom"), None, &host)
            .map(|m| m.filetype),
        Some("basename_ft".to_owned())
    );
    // Step 3: higher priority pattern_pos beats lower priority pattern_pos and extension
    assert_eq!(
        reg.match_filetype(Some("/a/special/hi.custom"), None, &host)
            .map(|m| m.filetype),
        Some("pos_pat_high".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("/a/special/other.custom"), None, &host)
            .map(|m| m.filetype),
        Some("pos_pat_low".to_owned())
    );
    // Captures passed to user callback
    assert_eq!(
        reg.match_filetype(Some("/repo/README.rst"), None, &host)
            .map(|m| m.filetype),
        Some("readme_rst".to_owned())
    );
    // Step 4: extension beats pattern_neg
    assert_eq!(
        reg.match_filetype(Some("/plain/file.custom"), None, &host)
            .map(|m| m.filetype),
        Some("ext_ft".to_owned())
    );
}

// ---------------------------------------------------------------------------
// 4. ${ENV} expansion & starsetf + ft_ignore_pat
// ---------------------------------------------------------------------------

#[test]
fn env_var_expansion_in_patterns() {
    let reg = FiletypeRegistry::new();
    let mut host = MockHost::default();

    // Without XDG_CONFIG_HOME, pattern `${XDG_CONFIG_HOME}/git/ignore` does not match
    assert_eq!(
        reg.match_filetype(Some("/my+cfg/git/ignore"), None, &host),
        None
    );

    // With XDG_CONFIG_HOME containing Lua-magic `+`, pesc escapes it cleanly
    host.env
        .insert("XDG_CONFIG_HOME".to_owned(), "/my+cfg".to_owned());
    assert_eq!(
        reg.match_filetype(Some("/my+cfg/git/ignore"), None, &host)
            .map(|m| m.filetype),
        Some("gitignore".to_owned())
    );
}

#[test]
fn starsetf_respects_ft_ignore_pat() {
    let reg = FiletypeRegistry::new();
    let mut host = MockHost::default();

    // `vimrc` pattern uses `starsetf('vim')`
    assert_eq!(
        reg.match_filetype(Some("/tmp/myvimrc_extra"), None, &host)
            .map(|m| m.filetype),
        Some("vim".to_owned())
    );

    // Setting g:ft_ignore_pat suppresses starsetf matches
    host.globals.insert(
        "ft_ignore_pat".to_owned(),
        GlobalVal::Str("myvimrc".to_owned()),
    );
    assert_eq!(
        reg.match_filetype(Some("/tmp/myvimrc_extra"), None, &host),
        None
    );
}

// ---------------------------------------------------------------------------
// 5. Hashbangs & content-based detection (`match_contents` + `conf` fallback)
// ---------------------------------------------------------------------------

#[test]
fn hashbang_detection_variants() {
    let reg = FiletypeRegistry::new();
    let host = DefaultFiletypeHost;

    let cases: &[(&[&str], &str)] = &[
        (&["#!/usr/bin/env bash", "echo hi"], "sh"),
        (&["#!/usr/bin/env -S FOO=1 python3", "print(1)"], "python"),
        (&["#!/usr/bin/env node", "console.log(1)"], "javascript"),
        (&["#!/bin/zsh", "setopt nullglob"], "zsh"),
        (&["#!/usr/bin/perl -w", "use strict;"], "perl"),
        (&["#!/bin/sh", "# comment", "exec wish \"$0\""], "tcl"),
        (&["#!/usr/bin/env lua", "print('hi')"], "lua"),
        // Falls back to extension table for `rs`
        (&["#!/usr/bin/env rs"], "rust"),
    ];

    for (lines, expected) in cases {
        let m = reg
            .match_filetype(Some("/tmp/script"), Some(lines), &host)
            .unwrap_or_else(|| panic!("expected `{expected}` for {lines:?}"));
        assert_eq!(m.filetype, *expected, "for {lines:?}");
        assert!(!m.is_fallback);
    }

    // Verify bash sets b:is_bash = 1
    let bash_lines = ["#!/usr/bin/env bash", "echo hi"];
    let bash = reg
        .match_filetype(Some("/tmp/script"), Some(&bash_lines), &host)
        .unwrap();
    assert!(bash.effects.contains(&BufferEffect::SetBufVar {
        name: "is_bash".to_owned(),
        value: GlobalVal::Int(1),
    }));
}

#[test]
fn match_contents_and_conf_fallback() {
    let reg = FiletypeRegistry::new();
    let host = DefaultFiletypeHost;

    let xml_lines = ["<?xml version=\"1.0\"?>", "<root/>"];
    assert_eq!(
        reg.match_filetype(None, Some(&xml_lines), &host)
            .map(|m| m.filetype),
        Some("xml".to_owned())
    );

    let diff_lines = ["--- a/foo", "+++ b/foo", "@@ -1 +1 @@"];
    assert_eq!(
        reg.match_filetype(None, Some(&diff_lines), &host)
            .map(|m| m.filetype),
        Some("diff".to_owned())
    );

    let yaml_lines = ["%YAML 1.2", "---"];
    assert_eq!(
        reg.match_filetype(None, Some(&yaml_lines), &host)
            .map(|m| m.filetype),
        Some("yaml".to_owned())
    );

    let zsh_lines = ["#compdef git", "_git() {}"];
    assert_eq!(
        reg.match_filetype(None, Some(&zsh_lines), &host)
            .map(|m| m.filetype),
        Some("zsh".to_owned())
    );

    // Step 7: conf fallback
    let conf_lines = ["# some config", "key = value"];
    let conf_match = reg
        .match_filetype(Some("/tmp/mystery"), Some(&conf_lines), &host)
        .expect("should fall back to conf");
    assert_eq!(conf_match.filetype, "conf");
    assert!(conf_match.is_fallback);

    // Suppressed when did_filetype() is true
    let host_did = MockHost {
        did_ft: true,
        ..Default::default()
    };
    assert_eq!(
        reg.match_filetype(Some("/tmp/mystery"), Some(&conf_lines), &host_did),
        None
    );
}

// ---------------------------------------------------------------------------
// 6. Ambiguous extensions & inline functions
// ---------------------------------------------------------------------------

#[test]
fn ambiguous_extensions_detection() {
    let reg = FiletypeRegistry::new();
    let default_host = DefaultFiletypeHost;

    // .h: cpp default, c with c_syntax_for_h, objcpp/objc with @interface
    let c_hdr = ["int foo(void);"];
    assert_eq!(
        reg.match_filetype(Some("foo.h"), Some(&c_hdr), &default_host)
            .map(|m| m.filetype),
        Some("cpp".to_owned())
    );
    let mut c_host = MockHost::default();
    c_host
        .globals
        .insert("c_syntax_for_h".to_owned(), GlobalVal::Int(1));
    assert_eq!(
        reg.match_filetype(Some("foo.h"), Some(&c_hdr), &c_host)
            .map(|m| m.filetype),
        Some("c".to_owned())
    );
    let objc_hdr = ["@interface Foo : NSObject", "@end"];
    assert_eq!(
        reg.match_filetype(Some("foo.h"), Some(&objc_hdr), &c_host)
            .map(|m| m.filetype),
        Some("objc".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("foo.h"), Some(&objc_hdr), &default_host)
            .map(|m| m.filetype),
        Some("objcpp".to_owned())
    );

    // .m: objc / octave / matlab / mma / murphi
    assert_eq!(
        reg.match_filetype(
            Some("a.m"),
            Some(&["#import <Foundation/Foundation.h>"]),
            &default_host
        )
        .map(|m| m.filetype),
        Some("objc".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.m"), Some(&["# octave comment"]), &default_host)
            .map(|m| m.filetype),
        Some("octave".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.m"), Some(&["% matlab comment"]), &default_host)
            .map(|m| m.filetype),
        Some("matlab".to_owned())
    );

    // .pl: prolog vs perl
    assert_eq!(
        reg.match_filetype(Some("a.pl"), Some(&[":- module(foo, [])."]), &default_host)
            .map(|m| m.filetype),
        Some("prolog".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.pl"), Some(&["use strict;"]), &default_host)
            .map(|m| m.filetype),
        Some("perl".to_owned())
    );

    // .v: coq vs verilog vs v
    assert_eq!(
        reg.match_filetype(Some("a.v"), Some(&["Theorem foo : True."]), &default_host)
            .map(|m| m.filetype),
        Some("coq".to_owned())
    );
    assert_eq!(
        reg.match_filetype(
            Some("a.v"),
            Some(&["module top(input clk);"]),
            &default_host
        )
        .map(|m| m.filetype),
        Some("verilog".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.v"), Some(&["fn main() {}"]), &default_host)
            .map(|m| m.filetype),
        Some("v".to_owned())
    );

    // .t: detect_seq(nroff, perl, 'tads')
    assert_eq!(
        reg.match_filetype(Some("a.t"), Some(&[".TH FOO 1"]), &default_host)
            .map(|m| m.filetype),
        Some("nroff".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.t"), Some(&["use Test::More;"]), &default_host)
            .map(|m| m.filetype),
        Some("perl".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.t"), Some(&["#charset \"us-ascii\""]), &default_host)
            .map(|m| m.filetype),
        Some("tads".to_owned())
    );

    // .tex: LaTeX vs ConTeXt vs plaintex
    assert_eq!(
        reg.match_filetype(
            Some("a.tex"),
            Some(&["\\documentclass{article}"]),
            &default_host
        )
        .map(|m| m.filetype),
        Some("tex".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.tex"), Some(&["\\starttext"]), &default_host)
            .map(|m| m.filetype),
        Some("context".to_owned())
    );

    // .asm: asmsyntax override + BufferEffect
    let asm_match = reg
        .match_filetype(Some("a.asm"), Some(&["; asmsyntax=nasm"]), &default_host)
        .unwrap();
    assert_eq!(asm_match.filetype, "nasm");
    assert!(asm_match.effects.contains(&BufferEffect::SetBufVar {
        name: "asmsyntax".to_owned(),
        value: GlobalVal::Str("nasm".to_owned()),
    }));

    // .mod: go.mod vs modula2 vs modsim3
    assert_eq!(
        reg.match_filetype(
            Some("/repo/go.mod"),
            Some(&["module example.com/a"]),
            &default_host
        )
        .map(|m| m.filetype),
        Some("gomod".to_owned())
    );

    // .fs / .f: forth vs fsharp / fortran
    assert_eq!(
        reg.match_filetype(Some("a.fs"), Some(&[": square dup * ;"]), &default_host)
            .map(|m| m.filetype),
        Some("forth".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.fs"), Some(&["let x = 42"]), &default_host)
            .map(|m| m.filetype),
        Some("fsharp".to_owned())
    );

    // Inline functions: .hook, /doc/*.txt modeline, .bak (detect_noext), ~ (tilde)
    assert_eq!(
        reg.match_filetype(Some("foo.hook"), Some(&["[Trigger]"]), &default_host)
            .map(|m| m.filetype),
        Some("confini".to_owned())
    );
    assert_eq!(
        reg.match_filetype(
            Some("/plugin/doc/help.txt"),
            Some(&["*help.txt*", "vim:tw=78:ft=help:norl:"]),
            &default_host
        )
        .map(|m| m.filetype),
        Some("help".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("main.rs.bak"), None, &default_host)
            .map(|m| m.filetype),
        Some("rust".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("main.rs~"), None, &default_host)
            .map(|m| m.filetype),
        Some("rust".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("configure.in"), None, &default_host)
            .map(|m| m.filetype),
        Some("config".to_owned())
    );

    // Additional ambiguous extensions: .cls, .bas, .inc, .d, .pro, .r, .sql
    assert_eq!(
        reg.match_filetype(
            Some("a.cls"),
            Some(&["\\NeedsTeXFormat{LaTeX2e}"]),
            &default_host
        )
        .map(|m| m.filetype),
        Some("tex".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.cls"), Some(&["VERSION 1.0 CLASS"]), &default_host)
            .map(|m| m.filetype),
        Some("vb".to_owned())
    );
    assert_eq!(
        reg.match_filetype(
            Some("a.bas"),
            Some(&["Attribute VB_Name = \"Mod1\""]),
            &default_host
        )
        .map(|m| m.filetype),
        Some("vb".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.bas"), Some(&["#include \"foo.bi\""]), &default_host)
            .map(|m| m.filetype),
        Some("freebasic".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.inc"), Some(&["<?php echo 1; ?>"]), &default_host)
            .map(|m| m.filetype),
        Some("php".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.inc"), Some(&["inherit cmake"]), &default_host)
            .map(|m| m.filetype),
        Some("bitbake".to_owned())
    );
    assert_eq!(
        reg.match_filetype(
            Some("a.d"),
            Some(&["syscall::open:entry { }"]),
            &default_host
        )
        .map(|m| m.filetype),
        Some("dtrace".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.d"), Some(&["module std.stdio;"]), &default_host)
            .map(|m| m.filetype),
        Some("d".to_owned())
    );
    assert_eq!(
        reg.match_filetype(
            Some("a.pro"),
            Some(&["/* header */", "int foo(int x);"]),
            &default_host
        )
        .map(|m| m.filetype),
        Some("cpp".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.r"), Some(&["REBOL [Title: \"t\"]"]), &default_host)
            .map(|m| m.filetype),
        Some("rebol".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("a.r"), Some(&["# R comment"]), &default_host)
            .map(|m| m.filetype),
        Some("r".to_owned())
    );
    let mut sql_host = MockHost::default();
    sql_host.globals.insert(
        "filetype_sql".to_owned(),
        GlobalVal::Str("plsql".to_owned()),
    );
    sql_host
        .globals
        .insert("cynlib_syntax_for_cpp".to_owned(), GlobalVal::Bool(true));
    assert_eq!(
        reg.match_filetype(Some("q.sql"), None, &sql_host)
            .map(|m| m.filetype),
        Some("plsql".to_owned())
    );
    assert_eq!(
        reg.match_filetype(Some("foo.cpp"), None, &sql_host)
            .map(|m| m.filetype),
        Some("cynlib".to_owned())
    );
}

#[test]
fn known_filetypes_collects_builtin_user_and_extra() {
    let mut reg = FiletypeRegistry::new();
    let host = DefaultFiletypeHost;
    reg.add_rules(
        AddRulesSpec {
            extension: vec![(
                "myext".to_owned(),
                UserRule::Static("mycustomft".to_owned()),
            )],
            ..Default::default()
        },
        &host,
    );
    let known = reg.known_filetypes(&["extra_ft".to_owned()]);
    assert!(known.contains("rust"));
    assert!(known.contains("python"));
    assert!(known.contains("lua"));
    assert!(known.contains("mycustomft"));
    assert!(known.contains("extra_ft"));
}

/// Haystacks for one pattern: a string built to match it, plus near misses.
fn literal_find_haystacks(pat: &str) -> Vec<String> {
    let body = pat.strip_prefix('^').unwrap_or(pat);
    let body = body.strip_suffix('$').unwrap_or(body);
    let mut built = String::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        match c {
            '%' => built.extend(chars.next()),
            '.' => {
                chars.next();
                built.push_str("ab/c");
            }
            _ => built.push(c),
        }
    }
    let mut out = vec![
        String::new(),
        built.clone(),
        format!("/x{built}"),
        format!("{built}y"),
        format!("/x/{built}/y"),
        built.repeat(2),
    ];
    if built.len() > 1 {
        out.push(built[1..].to_owned());
        out.push(built[..built.len() - 1].to_owned());
    }
    out
}

#[test]
fn lua_pat_literal_find_agrees_with_find_on_builtin_patterns() {
    let mut literal = 0usize;
    let all = tables::PATTERN_POS
        .iter()
        .chain(tables::PATTERN_NEG)
        .map(|r| r.pattern)
        .chain(tables::PATTERN_PARENTS.iter().map(|p| p.pattern));
    for pat in all {
        let haystacks = literal_find_haystacks(pat);
        for other in [
            "/etc/x.conf",
            "/home/u/.config/git/config",
            "Makefile",
            ".profile",
        ] {
            check_literal_find(other, pat, &mut literal);
        }
        for hay in &haystacks {
            check_literal_find(hay, pat, &mut literal);
        }
    }
    // 488 of the 698 built-in patterns are literal runs joined by `.*`.
    assert!(literal > 8 * 450, "only {literal} literal checks");
}

fn check_literal_find(hay: &str, pat: &str, literal: &mut usize) {
    if let Some(hit) = lua_pat::literal_find(hay, pat) {
        *literal += 1;
        assert_eq!(hit, lua_pat::find(hay, pat).is_some(), "{pat:?} on {hay:?}");
    }
}

#[test]
fn lua_pat_literal_find_edge_cases() {
    for (pat, hay) in [
        ("", ""),
        ("", "abc"),
        ("^", ""),
        ("$", "abc"),
        ("^$", ""),
        ("^$", "a"),
        ("^abc$", "abc"),
        ("^abc$", "abcabc"),
        ("^abc", "xabc"),
        ("abc$", "abcx"),
        ("%%$", "50%"),
        ("%%$", "50"),
        ("%$$", "a$"),
        ("^a.*b.*c$", "abc"),
        ("^a.*b.*c$", "acb"),
        ("^a.*b.*c$", "axxbyyc"),
        ("a.*a", "a"),
        ("a.*a", "aa"),
        ("^ab.*b$", "ab"),
        ("^ab.*b$", "abb"),
        ("x.*$", "x"),
        ("^.*%.conf$", ".conf"),
        ("%.git/", "a/.git/b"),
    ] {
        assert_eq!(
            lua_pat::literal_find(hay, pat),
            Some(lua_pat::find(hay, pat).is_some()),
            "{pat:?} on {hay:?}"
        );
    }
    // Anything but literal runs joined by `.*` goes to the interpreter.
    for pat in [
        "a*", "a+", "a-", "a?", ".", ".-", "%a", "[ab]", "(a)", "a$b", "a^", "%", "%1", "%bxy",
    ] {
        assert_eq!(lua_pat::literal_find("aab", pat), None, "{pat:?}");
    }
}

#[test]
fn env_pattern_cache_follows_env_value() {
    let mut host = MockHost::default();
    let pat = "^${RS032_DIR}/rs032%.conf$";
    assert_eq!(super::expand_envvar_pattern_cached(pat, &host), None);
    host.env.insert("RS032_DIR".to_owned(), "/a-b".to_owned());
    assert_eq!(
        super::expand_envvar_pattern_cached(pat, &host).as_deref(),
        Some("^/a%-b/rs032%.conf$")
    );
    host.env.insert("RS032_DIR".to_owned(), "/c".to_owned());
    assert_eq!(
        super::expand_envvar_pattern_cached(pat, &host).as_deref(),
        Some("^/c/rs032%.conf$")
    );
    host.env.remove("RS032_DIR");
    assert_eq!(super::expand_envvar_pattern_cached(pat, &host), None);
}
