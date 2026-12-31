# About rust-neovim

**This is an experimental, personal project.** I don't know Rust, and I am building it with the help of AI
coding agents.

rust-neovim is a fork of Neovim 0.12.6 whose editing core has been rewritten in Rust. The goal is to keep
Neovim's commands, editing behavior, configuration and plugin interfaces, so that you can use your existing
`init.lua` and plugins. [Two things](../README.md#how-it-differs-from-neovim) differ on purpose. The command
that starts the editor is `rvim`.

No C source file of Neovim's core is compiled any more. Some of its headers remain in `spec/` as input for
generated code. The code that connected the C core with the Rust core during
the port is gone too. LuaJIT, libuv and Tree-sitter are still linked, and the Neovim runtime files are
included, so LuaJIT code and external plugins keep their existing interfaces.
[Rust porting boundary](rust-boundary.md) has the details.

The project tries to find out how fast Neovim can get when its core is written in Rust, a memory-safe
language. A change made for speed has to show its gain in a measurement and must keep Neovim's behavior.

## Release baseline

| Item | Baseline |
| --- | --- |
| Current release | [`v0.5.1`](https://github.com/Sunwook-Hwang/rust-neovim/releases/tag/v0.5.1), 2026-12-31 |
| Release and default branch | `main` |
| Editor source revision | `7c0c840c84150f0081025018a7468bb8f2ee8d7a` |
| Neovim base | `v0.12.6`, revision `779c36969e31080503be2dfccbcc3f999e289606` |
| Platforms | Apple Silicon, macOS 15 or later; Linux x86_64, glibc 2.28 or later |

`RELEASE.json` in each package records the exact build revision and the Neovim
revision. `SHA256SUMS` on the release page identifies the downloadable files.

## Configuration and compatibility

Start with `rvim --clean`. Then use your normal configuration and check what you rely on: opening files,
Unicode input, undo/redo, search, window splits, Tree-sitter highlighting and LSP. The
configuration is in `~/.config/rvim`. The [README](../README.md#configuration) explains how to copy your Neovim
configuration there, which files each editor keeps, and how to use a `~/.vimrc`.

Not every plugin and configuration has been tested. The measured gains are for single operations and do not
mean that the whole editor is faster by the same amount.
