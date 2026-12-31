# rust-neovim

rust-neovim is a fork of Neovim 0.12.6 whose core has been ported from C to Rust. **It runs your `init.lua` as it is**
([where to put it](#configuration)). It is faster than Neovim, also on a single CPU core, for these reasons:

- **Searching for a plain word takes less work.** Neovim runs its regular expression engine, which is made for
  patterns such as `a.*b`, for every search. rust-neovim skips it when you look for ordinary text, and compares many
  letters at once. Replacing a word in 300,000 lines with `:%s` takes 8.35 ms; Neovim takes 61.1 ms.
- **Large files are not copied into memory.** For a file of 16 MiB or more, rust-neovim only remembers where the lines
  are, and loads the text when it needs it. A file of 50 MB opens in 18.7 ms; Neovim takes 131 ms.
- **Completion sorts the whole list in one step.** Neovim rates each suggestion of a language server separately. A
  list of 3,000 suggestions takes 3.54 ms; Neovim takes 9.55 ms.
- **It uses several CPU cores.** Neovim searches and highlights code on the same thread that handles your keys.
  rust-neovim shares a long search among several cores, and highlights several files at the same time. Six files of
  60,000 lines are highlighted after 0.25 s; Neovim takes 0.81 s. Rust's compiler checks that the threads share data
  safely.

The first three reasons do not need several cores. With [a single CPU](#performance) and without a configuration,
`:%s` in 300,000 lines takes 7.78 ms (Neovim 36.1 ms), and a file of 50 MB opens in 19.3 ms (Neovim 33.2 ms).

In none of our [21 measurements](#performance) is it worse than Neovim. This speed is also why it keeps up when AI
agents rewrite your open files many times a second.

It is meant to run your `init.lua` or `init.vim`, plugins (including those that use LuaJIT `ffi`), key mappings,
language servers and Tree-sitter parsers without changes, but not every plugin has been tested. The command that
starts it is `rvim`. It keeps [all its files apart](#configuration) from Neovim's, so you can use both editors side by
side. This is an experimental, personal project built with AI coding agents since October 2026
([about the project](docs/project.md), [history](#history)).
There are packages for Macs with Apple Silicon and for Linux x86_64.

Two things work differently from Neovim on purpose ([details](#how-it-differs-from-neovim)):

- When another program changes an open file, the buffer [follows at once](#open-files-keep-up-with-ai-agents), and your
  cursor and undo history stay. A buffer with unsaved changes is left alone, and the editor reports the conflict.
- A yank goes to the clipboard [without any setup](#the-clipboard-works-without-setup), also over SSH if your terminal
  allows it.

## Install

1. Download the package for your system from the
   [Releases page](https://github.com/Sunwook-Hwang/rust-neovim/releases).

   | System | Package | Needs |
   | --- | --- | --- |
   | Mac with Apple Silicon | `rust-neovim-macos-arm64.tar.gz` | macOS 15 or later |
   | Linux x86_64 | `rust-neovim-linux-x86_64.tar.gz` | glibc 2.28 or later, as in Debian 10, Ubuntu 20.04 and RHEL 8 (`ldd --version` shows it) |

   There is no Windows package.

2. In the directory with the downloaded file, unpack it and link the command `rvim`. On Linux, write
   `linux-x86_64` instead of `macos-arm64` in both lines.

   ```sh
   mkdir -p ~/.local/opt ~/.local/bin
   tar -xzf rust-neovim-macos-arm64.tar.gz -C ~/.local/opt
   ln -sf ~/.local/opt/rust-neovim-macos-arm64/rvim ~/.local/bin/rvim
   ```

3. On a Mac, allow the program to run. The package is not signed with an Apple developer certificate, so macOS may
   block it if you downloaded it with a browser.

   ```sh
   xattr -dr com.apple.quarantine ~/.local/opt/rust-neovim-macos-arm64
   ```

4. Add this line to `~/.zshrc` (zsh) or `~/.bashrc` (bash). `~/.local/bin` has to come first, because Homebrew's Vim
   also installs a command called `rvim`.

   ```sh
   export PATH="$HOME/.local/bin:$PATH"
   ```

5. If you use Neovim, copy its configuration. If `~/.config/rvim` already exists, rename it first.

   ```sh
   cp -R ~/.config/nvim/ ~/.config/rvim
   ```

   At the first start, your plugin manager installs your plugins again in rust-neovim's own directory. If it does not
   do that by itself, run its install command. If you installed the plugin manager itself by hand (vim-plug, for
   example), install it again under `~/.local/share/rvim`.

   To try rust-neovim without copying anything, start it with `NVIM_APPNAME=nvim rvim`. It then uses all of Neovim's
   directories, including registers, marks, history, undo and swap files.

6. Open a new terminal and start it.

   ```sh
   rvim file.txt
   ```

   `rvim --version` prints `NVIM v0.12.6`, so that plugins recognize it as Neovim. If it prints `VIM - Vi IMproved`,
   your shell found Homebrew's Vim; check the `PATH` line.

The package contains everything the editor needs, so you do not have to install Neovim or Rust.
`SHA256SUMS` on the release page has the checksums. To use a `~/.vimrc`, see [Configuration](#configuration).

**Update:** delete the old rust-neovim directory in `~/.local/opt`, then repeat steps 1 to 3. Your configuration and
plugins stay. The old command `rvi` is deprecated. It is still a symlink to `rvim` and will be removed in a later release.

**Going back to Neovim:** start `nvim` as before. rust-neovim does not change Neovim or its files, unless you start it
with `NVIM_APPNAME=nvim`. To remove rust-neovim, delete its directory in `~/.local/opt`, the link `~/.local/bin/rvim`
and the four `rvim` directories in the [table](#configuration).

## How it differs from Neovim

| | Neovim 0.12.6 | rust-neovim v0.5.1 | To get Neovim's behavior |
| :--- | :--- | :--- | :--- |
| Another program changes an open file | The editor notices at certain moments and reads the whole file again | The buffer follows at once, line by line | `:set noautoread`: files are checked only at those moments, and the editor asks before it reads one again |
| You yank, or select by dragging the mouse, and `'clipboard'` is not set | The text stays in the editor | The text goes to the clipboard | `:set clipboard=` (empty) |
| You press `p`, and `'clipboard'` is not set | Puts the last yanked or deleted text | Puts what was yanked, deleted or copied last, in the editor or in another program; over SSH, only text of the editor | `""p`, or `:set clipboard=` (empty) |
| `'clipboard'` is set, for example to `unnamedplus` | Yanks, deletes and `p` follow the option | The same, without a clipboard program; over SSH, `p` puts only text of the editor | Set `g:clipboard` |

Everything else is meant to be the same: commands, keys, the Lua and remote API, plugins and error messages. The
[release notes](docs/portable-release-notes.md#known-limits) list the known exceptions. With `rvim --clean`
or `rvim -u NONE`, changed files, yanks and `p` also work as in Neovim.

### Open files keep up with AI agents

![Another program edits a file that is open in Neovim 0.12.6 and in rust-neovim v0.5.1.](docs/assets/live-files.gif)

*A recording of both editors in real time. Neovim checks a file when its window gets the focus, for example, and that
does not happen here.*

Neovim checks a file at certain moments, for example when the editor gets the focus, and then reads the
whole file again. In rust-neovim the buffer follows at once, and normally only the lines that changed are replaced.

- When an AI agent, a formatter or `git checkout` writes to an open file, your marks, folds, cursor and undo
  history stay. `u` takes the change back. Hidden buffers follow too. On network drives this can take 2 seconds.
- A buffer with unsaved changes is never overwritten. You see the conflict, and `:RvimConflict` lets you keep
  your text, take the file, merge the two or compare them.
- `:set noautoread` turns this off. See `:help rvim-live`.

In a stress test of the v0.5.1 macOS package, a script changed open files 1,609 times at random (overwriting,
replacing, appending, deleting, `git checkout`) while a simulated user typed, undid and saved. The editor did not crash
and no text was lost ([`live_files_stress.py`](tests/live_files_stress.py)).

The table shows how long a key takes while 20 open files are each rewritten 10 times a second and a `:terminal` prints
nonstop, with a large configuration (280 keys for each value):

<!-- GENERATED load: tests/benchmarks/v051/readme.py -->

| Milliseconds, lower is better | Neovim 0.12.6 | **rust-neovim v0.5.1** |
| :--- | ---: | ---: |
| Key in normal mode, median | 0.77 | 0.48 |
| Key in normal mode, slowest 1% | 5.71 | 1.04 |
| Typing a character, median | 2.27 | 1.96 |
| Typing a character, slowest 1% | 30.8 | 6.53 |

<!-- END load -->

### The clipboard works without setup

You do not have to set an option or install a clipboard program. Every yank without a register name goes to the
clipboard, and so does text that you select by dragging the mouse. `p` puts the text that was yanked, deleted or
copied last, in the editor or in another program. Text that you delete does not replace the clipboard.

**If your configuration sets `'clipboard'`, the option decides, as in Neovim:**

| Your configuration | Yank | Delete (`dd`, `x`, `cw`) | `p` |
| :--- | :--- | :--- | :--- |
| does not set `'clipboard'` | to the clipboard | stays in the editor | what was yanked, deleted or copied last |
| `clipboard=unnamedplus` | to the clipboard | to the clipboard | from the clipboard |
| `clipboard=` (empty) | stays in the editor | stays in the editor | the last text of the editor |

To keep the registers and the clipboard apart, as Neovim does without a setting, put this in your configuration:

```lua
vim.o.clipboard = ''
```

In all three cases registers work as in Neovim: `"ayy` and `"ap`, `"_d` and mappings such as `"_dP`, and `"+y` and
`"+p` for the clipboard. `:set clipboard&` brings the default of rust-neovim back.

Over SSH, what goes to the clipboard reaches your own computer if your terminal allows it. The feature is called
OSC 52, and not every terminal has it. `p` then puts the last text of the editor; for text from outside, use the paste
key of your terminal. In tmux, add `set -g set-clipboard on` to its configuration. On Linux with Wayland, `p` can miss
text from another program when `'clipboard'` is not set; use `"+p` there.

If you set `g:clipboard`, your clipboard program is used, as in Neovim. In a graphical front end made for Neovim, the
clipboard also works as in Neovim. See `:help rvim-clipboard`.

### Parsing and searching run in parallel

Neovim parses and searches on the same thread that handles your keys. In rust-neovim v0.5.1 the main thread handles
keys, edits and drawing, and up to 7 worker threads do much of the heavy work in parallel. The design follows that of
the Zed editor. The test suite compares the results with Neovim's.

| Work | Neovim 0.12.6 | rust-neovim v0.5.1 |
| :--- | :--- | :--- |
| Tree-sitter parsing longer than 3 ms | main thread, a slice at a time | worker threads, several files at once |
| Highlighting the rows around the screen | main thread, when they are drawn | worker threads, in advance |
| Matching in long searches: `/`, `n`, `:s`, `:g`, `:vimgrep` | main thread | main thread and other threads |
| Flushing swap and undo files to the disk | main thread | mostly worker threads |

Workers read a snapshot of the buffer that shares its memory instead of copying it. For a file of 60,000 lines,
making one takes 0.02 ms. When you edit, work that is no longer needed is cancelled, and a result is used only if
it still matches the text. Workers also run at a lower priority than the main thread, so that they rarely hold up
your keys.

Short searches stay on the main thread. In files of 16 MiB and more, searches with complex patterns and highlighting in
advance stay there too.

Measured with Lua files of 60,000 lines and Tree-sitter highlighting:

| Milliseconds, lower is better | Neovim 0.12.6 | v0.5.0 | **v0.5.1** |
| :--- | ---: | ---: | ---: |
| Typing a character in a file of 60,000 lines | 3.46 | 3.27 | 1.73 |
| Slowest of 40 typed characters | 10.8 | 12.0 | 2.07 |
| Showing six files at once, until all are highlighted | 810 | 814 | 248 |
| Showing one file, until it is highlighted | 152 | 160 | 165 |

These are medians of 9 rounds without a configuration, measured with [`parse.py`](tests/benchmarks/v051/parse.py).
"Highlighted" means that the syntax tree of the whole file is ready. For a single file rust-neovim takes longer than Neovim:
165 ms against 152 ms.

### New Lua modules

Plugins and scripts can call three new modules:

| Module | What it does |
| :--- | :--- |
| `vim.rvim.comments` | Keeps comments on lines of code and moves them along with the code. An agent reads and answers them with `rvim --comments`. |
| `vim.rvim.restore` | Saves the state of a project's files and restores it later, without changing the Git repository. |
| `vim.rvim.sessions` | Finds the sessions of the AI agents Claude Code, Codex and Antigravity (`agy`) that work on the same repository and sends them text. |

They have no user interface yet.

## Performance

![Medians of eight workloads for rust-neovim v0.5.1 and Neovim 0.12.6. The tables below have the values.](docs/benchmarks/v051.svg)

In none of the 21 measurements (the 20 timings below and [memory](#memory)) is the median of rust-neovim worse than
that of Neovim 0.12.6. "While 20 files change" means that 20 open files are being rewritten while a `:terminal` prints
nonstop.

With a large personal configuration, written in Lua, with Tree-sitter highlighting and without third-party plugins:

<!-- GENERATED configured: tests/benchmarks/v051/readme.py -->

| Milliseconds, lower is better | Neovim 0.12.6 | v0.5.0 | **v0.5.1** | v0.5.1 vs Neovim |
| :--- | ---: | ---: | ---: | ---: |
| **Start** | | | | |
| Without a file | 25.1 | 24.3 | 24.1 | −4% |
| File of 2,000 lines | 37.6 | 35.2 | 34.3 | −9% |
| File of 20,000 lines | 42.3 | 37.8 | 36.2 | −14% |
| Git repository with 10 worktrees | 31.8 | 31.5 | 30.8 | −3% |
| **Keys and scrolling** | | | | |
| Key in normal mode | 0.56 | 0.41 | 0.40 | −30% |
| Typing a character | 1.99 | 1.81 | 1.69 | −15% |
| Scrolling plain text | 2.38 | 2.34 | 2.33 | −2% |
| Scrolling Lua with Tree-sitter highlighting | 2.90 | 2.67 | 2.68 | −8% |
| **Keys while 20 files change** | | | | |
| Key in normal mode | 0.77 | 0.58 | 0.48 | −38% |
| Typing a character | 2.27 | 3.36 | 1.96 | −14% |
| **Opening a large file** | | | | |
| 1 MB | 5.48 | 3.01 | 2.74 | −50% |
| 10 MB | 28.0 | 5.53 | 5.01 | −82% |
| 50 MB | 131 | 18.5 | 18.7 | −86% |
| **Commands** | | | | |
| Search in 300,000 lines | 9.63 | 1.90 | 1.84 | −81% |
| `:%s` in 300,000 lines | 61.1 | 18.8 | 8.35 | −86% |
| Yank and put 500 lines | 13.6 | 12.0 | 1.53 | −89% |
| Undo and redo 1,000 changes | 9.60 | 7.41 | 7.10 | −26% |
| Completion with 3,000 language server entries | 9.55 | 9.80 | 3.54 | −63% |
| Filling and opening a quickfix list of 20,000 entries | 462 | 456 | 454 | −2% |
| 10 MB of output in `:terminal` | 436 | 278 | 279 | −36% |

<!-- END configured -->

<details>
<summary>The same workloads without a configuration</summary>

<!-- GENERATED clean: tests/benchmarks/v051/readme.py -->

| Milliseconds, lower is better | Neovim 0.12.6 | v0.5.0 | **v0.5.1** | v0.5.1 vs Neovim |
| :--- | ---: | ---: | ---: | ---: |
| **Start** | | | | |
| Without a file | 10.9 | 10.6 | 10.6 | −3% |
| File of 2,000 lines | 23.6 | 19.5 | 19.3 | −18% |
| File of 20,000 lines | 24.6 | 20.8 | 20.0 | −19% |
| Git repository with 10 worktrees | 17.0 | 16.0 | 15.8 | −7% |
| **Keys and scrolling** | | | | |
| Key in normal mode | 0.17 | 0.10 | 0.10 | −44% |
| Typing a character | 1.24 | 1.04 | 1.05 | −15% |
| Scrolling plain text | 2.11 | 2.01 | 2.02 | −4% |
| Scrolling Lua with Tree-sitter highlighting | 2.63 | 2.30 | 2.33 | −11% |
| **Keys while 20 files change** | | | | |
| Key in normal mode | 0.26 | 0.19 | 0.17 | −38% |
| Typing a character | 1.30 | 1.25 | 1.15 | −12% |
| **Opening a large file** | | | | |
| 1 MB | 1.92 | 1.25 | 1.26 | −34% |
| 10 MB | 10.3 | 4.80 | 4.79 | −53% |
| 50 MB | 35.8 | 17.8 | 17.8 | −50% |
| **Commands** | | | | |
| Search in 300,000 lines | 11.4 | 2.20 | 1.66 | −85% |
| `:%s` in 300,000 lines | 38.5 | 5.58 | 5.44 | −86% |
| Yank and put 500 lines | 2.14 | 1.01 | 0.93 | −56% |
| Undo and redo 1,000 changes | 7.71 | 6.47 | 6.57 | −15% |
| Completion with 3,000 language server entries | 9.62 | 9.78 | 3.48 | −64% |
| Filling and opening a quickfix list of 20,000 entries | 458 | 449 | 447 | −2% |
| 10 MB of output in `:terminal` | 439 | 278 | 276 | −37% |

<!-- END clean -->

</details>

<details>
<summary>With a single CPU, without a configuration</summary>

Here the editors were told that the computer has one CPU, so rust-neovim starts only one worker thread. Of the 21
measurements, 19 are better than Neovim's. The two for typing a character are 1% and 2% slower, which is much less than
the spread between the rounds. This was a run of its own. Keys took longer in it with all three editors, so compare the
values only within this table.

<!-- GENERATED one_cpu: tests/benchmarks/v051/readme.py -->

| Milliseconds, lower is better | Neovim 0.12.6 | v0.5.0 | **v0.5.1** | v0.5.1 vs Neovim |
| :--- | ---: | ---: | ---: | ---: |
| **Start** | | | | |
| Without a file | 11.3 | 10.8 | 10.6 | −6% |
| File of 2,000 lines | 23.6 | 19.3 | 18.8 | −20% |
| File of 20,000 lines | 24.3 | 20.2 | 19.1 | −22% |
| Git repository with 10 worktrees | 16.9 | 16.1 | 15.9 | −6% |
| **Keys and scrolling** | | | | |
| Key in normal mode | 0.58 | 0.47 | 0.48 | −16% |
| Typing a character | 3.54 | 3.87 | 3.59 | +2% |
| Scrolling plain text | 3.25 | 6.50 | 3.12 | −4% |
| Scrolling Lua with Tree-sitter highlighting | 6.40 | 5.62 | 3.62 | −43% |
| **Keys while 20 files change** | | | | |
| Key in normal mode | 0.71 | 0.61 | 0.59 | −18% |
| Typing a character | 4.26 | 4.39 | 4.30 | +1% |
| **Opening a large file** | | | | |
| 1 MB | 5.61 | 5.38 | 5.34 | −5% |
| 10 MB | 14.3 | 10.3 | 11.0 | −23% |
| 50 MB | 33.2 | 19.0 | 19.3 | −42% |
| **Commands** | | | | |
| Search in 300,000 lines | 15.1 | 0.93 | 0.84 | −94% |
| `:%s` in 300,000 lines | 36.1 | 8.62 | 7.78 | −78% |
| Yank and put 500 lines | 7.75 | 2.89 | 2.97 | −62% |
| Undo and redo 1,000 changes | 9.63 | 9.87 | 9.01 | −6% |
| Completion with 3,000 language server entries | 8.72 | 9.23 | 3.32 | −62% |
| Filling and opening a quickfix list of 20,000 entries | 446 | 436 | 437 | −2% |
| 10 MB of output in `:terminal` | 427 | 267 | 264 | −38% |

<!-- END one_cpu -->

These are medians of 7 or 15 rounds, and the load average stayed below 4. The operating system still had all CPUs, so a
computer that really has one CPU can give other values.

</details>

<details>
<summary>How this was measured</summary>

- Medians of 7 to 15 rounds on a Mac mini (Apple M4, macOS) on 2026-12-31. In each round the three editors ran one
  after the other, and the order alternated. They ran without swap file and ShaDa.
- The v0.5.1 builds were made a few hours before the tag and are not the released package. Starting without a file,
  search and `:s` were measured again an hour after the rest, with a newer build that made `:s` faster.
- The machine was not always idle. Its load average was above 4 in many rounds, mostly without a configuration (keys,
  scrolling, start) and in the rows "while 20 files change". `v051.json` has the number of these rounds for each row.
- Yank and put: with this configuration Neovim starts a clipboard program for each yank and put. rust-neovim hands
  the text to the terminal, whose work is not counted.
- Completion uses a simulated language server.
- The time to open the 10 MB file with a configuration varies: a later run gave 8.9 ms, against 27.3 ms in Neovim.
- Made with [`bench.py`](tests/benchmarks/v051/bench.py). [`v051.json`](docs/benchmarks/v051.json) has the median,
  minimum and maximum of each row.

</details>

### Memory

Memory footprint after a file of 2,000 lines was opened and closed 100 times:

<!-- GENERATED memory: tests/benchmarks/v051/readme.py -->

| MiB, lower is better | Neovim 0.12.6 | v0.5.0 | **v0.5.1** | v0.5.1 vs Neovim |
| :--- | ---: | ---: | ---: | ---: |
| With a large configuration | 12.5 | 12.3 | 12.3 | −2% |
| Without a configuration | 8.41 | 8.06 | 8.16 | −3% |

<!-- END memory -->

These numbers do not include the program file itself, which is larger in rust-neovim. The resident set size (RSS)
includes it: in v0.2.1 it was 10 MiB above Neovim's after startup ([report](docs/benchmarks/memory-v021.md)).

## Configuration

rust-neovim is independent of Neovim. Each editor has its own configuration and its own files:

| What | Neovim | rust-neovim |
| :--- | :--- | :--- |
| Configuration | `~/.config/nvim` | `~/.config/rvim` |
| Plugins, and what they install (parsers, language servers) | `~/.local/share/nvim` | `~/.local/share/rvim` |
| Registers, marks and command history (the ShaDa file), undo and swap files, views, log | `~/.local/state/nvim` | `~/.local/state/rvim` |
| Cache | `~/.cache/nvim` | `~/.cache/rvim` |

We recommend keeping them separate: nothing you do in one editor then changes the other. Step 5 of
[Install](#install) copies your configuration.

- If your configuration names a directory such as `~/.config/nvim` itself, use `vim.fn.stdpath('config')`
  instead. It gives the right directory in both editors.
- `rvim --clean` starts without any configuration.

A `~/.vimrc` is not read on its own. To use it, put this in `~/.config/rvim/init.vim`:

```vim
set runtimepath^=~/.vim runtimepath+=~/.vim/after
let &packpath = &runtimepath
source ~/.vimrc
```

As in Neovim, Vim9 script does not work, and neither do options that Neovim removed, such as
`'ttymouse'`.

## What is Rust and what is still C

The build does not compile any C file of Neovim's core. These C libraries, which Neovim uses, have been rewritten in
Rust too: `libmpack`, `libtermkey`, `lua-cjson`, `xdiff`, `libvterm`, `utf8proc`, `luv`, LPeg and `unibilium`. These C
libraries are still linked:

| Library | Why it stays |
| --- | --- |
| LuaJIT 2.1 | runs Lua plugins, including those that use `ffi` |
| libuv | event loop, shared with plugins through `vim.uv` |
| Tree-sitter | compiled grammar parsers use its C ABI |
| mimalloc | memory allocator |
| libc / iconv (+ Windows `kernel32`) | interface to the operating system |

[Rust boundary](docs/rust-boundary.md) lists where the code of this repository declares C functions.

## Build

You need:

- **macOS 15 or later (Apple Silicon):** Xcode Command Line Tools and
  `brew install cmake ninja rust python3`.
- **Linux x86_64 (glibc 2.28 or later):** `cmake` (<4), `ninja`, `gcc`/`g++`, `rustup` (a current
  stable Rust; releases use 1.100), `python3` 3.12 or later, `git`, `curl`, GNU `make`.

```sh
git clone --branch main https://github.com/Sunwook-Hwang/rust-neovim.git && cd rust-neovim
cargo fetch --locked           # downloads the Rust crates
make build && make promote
./rvim
```

The first build also downloads libuv, LuaJIT, Tree-sitter and its parsers and compiles them. `make promote` copies the
finished build to `build/stable`, which `./rvim` starts. `make test`
runs the full test suite and compares the result with Neovim 0.12.6. [Building](docs/building.md) covers
the tests, portable packages, optimized builds and troubleshooting.

## History

Work on rust-neovim began on 4 October 2026.

| Date | Version | What happened |
| :--- | :--- | :--- |
| 2026-10-04 | | First commit |
| 2026-10-05 | v0.1.0-experimental.1 | First packages for macOS and Linux |
| 2026-11-24 | | The last 3 of the 178 C files of Neovim's core are replaced by Rust |
| 2026-12-05 | v0.4.0 | Parsing in the background, searching on several CPU cores, a store of its own for large files |
| 2026-12-05 | v0.4.3 | The build no longer needs Neovim's source tree |
| 2026-12-30 | v0.5.0 | From 17,903 `unsafe` blocks to 180 |
| 2026-12-31 | v0.5.1 | Several files are parsed at the same time, open files follow changes by other programs, the clipboard works without setup |

The commits of these versions are in this repository. The older ones have the source code only, without the tests and the
build scripts.

## License

rust-neovim has the same license as Neovim: [Apache 2.0](LICENSE), except for the parts that Neovim received under
the Vim license and the libraries that have a license of their own. [NOTICE](NOTICE) has the text of the Vim license
and lists the libraries that were ported or included, with their licenses. Code written new for this project is also
available under [MIT](LICENSE-MIT).

rust-neovim is an independent project. It is not affiliated with or endorsed by the Neovim project.
