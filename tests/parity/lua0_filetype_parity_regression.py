#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""Filetype detection (`filetype.lua`) across 240+ files, rvim vs official Neovim.

Opens every file of a corpus (170+ extensions, 35+ exact filenames and dotfiles, 25+
content/shebang/ambiguous-extension files, compressed/ignored extensions) and compares
&filetype, plus g:did_load_filetypes, g:ft_ignore_pat, b:is_bash/b:is_posix from shebangs and
the filetype of a new (nonexistent) .rs file.
"""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import json
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

EXTENSION_SAMPLES: list[str] = [
    "rs", "py", "pyi", "lua", "scm", "c", "cpp", "cc", "cxx", "hpp", "hh", "hxx",
    "go", "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "java", "kt", "kts",
    "swift", "rb", "php", "sh", "bash", "zsh", "fish", "vim", "toml", "yaml", "yml",
    "json", "jsonc", "json5", "xml", "html", "htm", "xhtml", "css", "scss", "sass",
    "less", "md", "markdown", "rst", "tex", "bib", "sql", "graphql", "gql", "proto",
    "zig", "nim", "ml", "mli", "hs", "lhs", "ex", "exs", "erl", "hrl", "clj", "cljs",
    "cljc", "edn", "scala", "sc", "dart", "el", "lisp", "jl", "R", "tf", "tfvars",
    "hcl", "nix", "cmake", "mk", "mak", "diff", "patch", "ini", "cfg", "conf",
    "csv", "tsv", "svg", "vue", "svelte", "astro", "sol", "wgsl", "glsl", "vert",
    "frag", "geom", "comp", "asm", "s", "S", "awk", "sed", "ps1", "bat", "cmd",
    "dockerfile", "env", "log", "txt", "org", "typ", "gleam", "sv", "svh", "vhd",
    "vhdl", "tcl", "pm", "raku", "rakumod", "ada", "adb", "ads", "f90", "f95",
    "for", "cob", "pas", "d", "cr", "groovy", "gradle", "sbt", "cabal", "opam",
    "rockspec", "gemspec", "podspec", "plist", "desktop", "service", "socket",
    "timer", "mount", "nginx", "bzl", "star", "cue", "dhall", "jq", "rego", "thrift",
    "fbs", "capnp", "ron", "kdl", "prisma", "ejs", "hbs", "pug", "haml", "slim",
    "twig", "j2", "jinja", "jinja2", "liquid", "erb", "coffee", "elm", "purs",
    "res", "resi", "cs", "vb", "csproj", "sln", "xaml", "razor", "mm", "cu", "cuh",
    "hlsl", "fx", "po", "pot", "man", "1", "3", "5", "8", "dot", "gv", "plantuml",
    "mermaid", "mmd", "sparql", "ttl", "wat", "wast", "ll", "td", "mlir", "gn", "gni",
    "bp", "ninja", "ld", "lds", "map", "hex", "srec", "csv",
]

# 35+ exact filenames & dotfiles
FILENAME_SAMPLES: list[tuple[str, str]] = [
    ("Makefile", "all:\n\techo hi\n"),
    ("GNUmakefile", "all:\n\techo hi\n"),
    ("Dockerfile", "FROM alpine:3.20\n"),
    ("Containerfile", "FROM alpine:3.20\n"),
    ("CMakeLists.txt", "cmake_minimum_required(VERSION 3.20)\n"),
    ("Cargo.toml", "[package]\nname = 'demo'\n"),
    ("Cargo.lock", "version = 3\n"),
    ("Justfile", "default:\n  echo hi\n"),
    ("Vagrantfile", "Vagrant.configure('2') do |c|\nend\n"),
    ("Gemfile", "source 'https://rubygems.org'\n"),
    ("Rakefile", "task :default do\nend\n"),
    ("Brewfile", "brew 'git'\n"),
    ("Podfile", "platform :ios, '16.0'\n"),
    ("Jenkinsfile", "pipeline { agent any }\n"),
    ("Procfile", "web: ./server\n"),
    ("BUILD", "cc_binary(name = 'a')\n"),
    ("WORKSPACE", "workspace(name = 'a')\n"),
    ("meson.build", "project('demo', 'c')\n"),
    ("meson_options.txt", "option('foo', type: 'boolean')\n"),
    (".bashrc", "export FOO=1\n"),
    (".zshrc", "export FOO=1\n"),
    (".profile", "export FOO=1\n"),
    (".vimrc", "set nocompatible\n"),
    (".gitconfig", "[user]\n\tname = Test\n"),
    (".gitignore", "target/\n"),
    (".gitattributes", "* text=auto\n"),
    (".editorconfig", "root = true\n"),
    (".npmrc", "registry=https://registry.npmjs.org/\n"),
    (".prettierrc", "{}\n"),
    (".eslintrc", "{}\n"),
    ("go.mod", "module example.com/demo\n"),
    ("go.sum", ""),
    ("package.json", "{}\n"),
    ("tsconfig.json", "{}\n"),
    ("flake.nix", "{ outputs = { self }: {}; }\n"),
    ("pyproject.toml", "[project]\nname = 'demo'\n"),
    ("requirements.txt", "pytest==8.0.0\n"),
    ("setup.cfg", "[metadata]\nname = demo\n"),
    ("docker-compose.yml", "services: {}\n"),
    ("README.md", "# Demo\n"),
]

# 25+ content/shebang/ambiguous-extension & ignored-extension samples
CONTENT_SAMPLES: list[tuple[str, str]] = [
    ("shebang_py", "#!/usr/bin/env python3\nprint(1)\n"),
    ("shebang_bash", "#!/bin/bash\necho hi\n"),
    ("shebang_sh", "#!/bin/sh\necho hi\n"),
    ("shebang_lua", "#!/usr/bin/env lua\nprint(1)\n"),
    ("shebang_node", "#!/usr/bin/env node\nconsole.log(1)\n"),
    ("shebang_ruby", "#!/usr/bin/env ruby\nputs 1\n"),
    ("shebang_perl", "#!/usr/bin/env perl\nprint 1;\n"),
    ("shebang_zsh", "#!/usr/bin/env zsh\necho hi\n"),
    ("shebang_fish", "#!/usr/bin/env fish\necho hi\n"),
    ("shebang_php", "#!/usr/bin/env php\n<?php echo 1;\n"),
    ("shebang_awk", "#!/usr/bin/env awk -f\nBEGIN { print 1 }\n"),
    ("hdr_c.h", "int foo(int x);\n"),
    ("hdr_cpp.h", "#pragma once\nnamespace demo { class Foo {}; }\n"),
    ("hdr_objc.h", "@interface Foo : NSObject\n@end\n"),
    ("src_objc.m", "#import <Foundation/Foundation.h>\n@implementation Foo\n@end\n"),
    ("src_matlab.m", "% MATLAB function\nfunction y = foo(x)\n  y = x + 1;\nend\n"),
    ("src_perl.pl", "use strict;\nuse warnings;\nmy $x = 1;\n"),
    ("src_prolog.pl", "parent(alice, bob).\nancestor(X, Y) :- parent(X, Y).\n"),
    ("doc_tex.cls", "\\NeedsTeXFormat{LaTeX2e}\n\\ProvidesClass{demo}\n"),
    ("test_perl.t", "use strict;\nuse Test::More tests => 1;\nok(1);\n"),
    ("hdl_verilog.v", "module top(input wire clk);\nendmodule\n"),
    ("proof_coq.v", "Theorem t : True.\nProof. exact I. Qed.\n"),
    ("stat_r.r", "x <- c(1, 2, 3)\nmean(x)\n"),
    ("src_fsharp.fs", "module Demo\nlet x = 42\n"),
    ("ignored_archive.tar.gz", ""),
    ("ignored_zip.zip", ""),
    ("ignored_bz2.bz2", ""),
]


def build_corpus(proj: Path) -> list[tuple[str, Path]]:
    seen_names: set[str] = set()
    corpus: list[tuple[str, Path]] = []

    ext_dir = proj / "ext"
    ext_dir.mkdir()
    for ext in EXTENSION_SAMPLES:
        name = f"sample.{ext}"
        if name in seen_names:
            continue
        seen_names.add(name)
        p = ext_dir / name
        p.write_text("", encoding="utf-8")
        corpus.append((f"ext/{name}", p))

    fn_dir = proj / "exact"
    fn_dir.mkdir()
    for fname, content in FILENAME_SAMPLES:
        p = fn_dir / fname
        p.write_text(content, encoding="utf-8")
        corpus.append((f"exact/{fname}", p))

    ct_dir = proj / "content"
    ct_dir.mkdir()
    for fname, content in CONTENT_SAMPLES:
        p = ct_dir / fname
        p.write_text(content, encoding="utf-8")
        corpus.append((f"content/{fname}", p))

    return corpus


PROBE = r"""
vim.cmd("filetype plugin indent off | filetype on")
local proj = vim.env.FT_PROJ
local items = vim.json.decode(table.concat(vim.fn.readfile(vim.env.FT_MANIFEST), "\n"))
local res = {}
for _, pair in ipairs(items) do
  local label, path = pair[1], pair[2]
  vim.cmd("silent edit! " .. vim.fn.fnameescape(path))
  local buf = vim.api.nvim_get_current_buf()
  res[label] = vim.api.nvim_get_option_value("filetype", { buf = buf })
  vim.cmd("silent bwipeout! " .. buf)
end
vim.cmd("silent edit! " .. vim.fn.fnameescape(proj .. "/content/shebang_bash"))
local is_bash = vim.b.is_bash or false
vim.cmd("silent edit! " .. vim.fn.fnameescape(proj .. "/content/shebang_sh"))
local is_posix = vim.b.is_posix or false
vim.cmd("silent edit! " .. vim.fn.fnameescape(proj .. "/nonexistent_new.rs"))
local newfile_rs = vim.api.nvim_get_option_value("filetype", { buf = 0 })
vim.fn.writefile({ vim.json.encode({
  corpus = res,
  state = {
    did_load_filetypes = vim.g.did_load_filetypes,
    ft_ignore_pat = vim.g.ft_ignore_pat,
    is_bash = is_bash,
    is_posix = is_posix,
    newfile_rs = newfile_rs,
  },
}) }, vim.env.PARITY_RESULT)
"""


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="lua0-ft-") as td:
        root = Path(td).resolve()
        proj = root / "proj"
        proj.mkdir()
        corpus = build_corpus(proj)
        assert len(corpus) >= 240, f"expected >=240 corpus files, got {len(corpus)}"
        manifest = root / "manifest.json"
        manifest.write_text(json.dumps([[label, str(p)] for label, p in corpus]), encoding="utf-8")

        def check(got: dict) -> list[str]:
            n = len(got["corpus"])
            return [] if n == len(corpus) else [f"rvim reported {n} of {len(corpus)} files"]

        return compare(Path(__file__).stem, PROBE, pre_args=["--noplugin"], timeout=60, check=check,
                       env={"FT_PROJ": str(proj), "FT_MANIFEST": str(manifest)})


if __name__ == "__main__":
    raise SystemExit(main())
