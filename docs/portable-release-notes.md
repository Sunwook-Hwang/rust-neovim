# rust-neovim v0.5.2

rust-neovim is a fork of Neovim 0.12.6 whose core has been ported from C to Rust. It is faster than Neovim, also on a single CPU core, for these reasons:

- **Searching for a plain word takes less work.** Neovim runs its regular expression engine, which is made for patterns such as `a.*b`, for every search. rust-neovim skips it when you look for ordinary text, and compares many letters at once. Replacing a word in 300,000 lines with `:%s` takes 8.35 ms; Neovim takes 61.1 ms.
- **Large files are not copied into memory.** For a file of 16 MiB or more, rust-neovim only remembers where the lines are, and loads the text when it needs it. A file of 50 MB opens in 18.7 ms; Neovim takes 131 ms.
- **Completion sorts the whole list in one step.** Neovim rates each suggestion of a language server separately. A list of 3,000 suggestions takes 3.54 ms; Neovim takes 9.55 ms.
- **It uses several CPU cores.** Neovim searches and highlights code on the same thread that handles your keys. rust-neovim shares a long search among several cores, and highlights several files at the same time. Six files of 60,000 lines are highlighted after 0.25 s; Neovim takes 0.81 s. Rust's compiler checks that the threads share data safely.

The first three reasons do not need several cores. With a single CPU and without a configuration, `:%s` in 300,000 lines takes 7.78 ms (Neovim 36.1 ms), and a file of 50 MB opens in 19.3 ms (Neovim 33.2 ms). The [README](https://github.com/Sunwook-Hwang/rust-neovim#performance) has the whole table.

In none of our 21 measurements is it worse than Neovim; the numbers are under "Speed" below. This speed is also why it keeps up when AI agents rewrite your open files many times a second.

It is meant to run your `init.lua` or `init.vim` and your plugins without changes, but not every plugin has been tested. Two things work differently on purpose: the clipboard, and files that other programs change. This is an experimental, personal project built with AI coding agents.

## Install and use

The command that starts rust-neovim is `rvim`. You can keep using your Neovim configuration: copy it to `~/.config/rvim` (step 5).

1. Download the package for your system from the assets of this release.

   | System | Package | Needs |
   | --- | --- | --- |
   | Mac with Apple Silicon | `rust-neovim-macos-arm64.tar.gz` | macOS 15 or later |
   | Linux x86_64 | `rust-neovim-linux-x86_64.tar.gz` | glibc 2.28 or later, as in Debian 10, Ubuntu 20.04 and RHEL 8 (`ldd --version` shows it) |

   There is no Windows package and no AppImage.

2. In the directory with the downloaded file, unpack it and link the command `rvim`. On Linux, write `linux-x86_64` instead of `macos-arm64` in both lines.

   ```sh
   mkdir -p ~/.local/opt ~/.local/bin
   tar -xzf rust-neovim-macos-arm64.tar.gz -C ~/.local/opt
   ln -sf ~/.local/opt/rust-neovim-macos-arm64/rvim ~/.local/bin/rvim
   ```

3. On a Mac, allow the program to run. The package is not signed with an Apple developer certificate, so macOS may block it if you downloaded it with a browser.

   ```sh
   xattr -dr com.apple.quarantine ~/.local/opt/rust-neovim-macos-arm64
   ```

4. Add this line to `~/.zshrc` (zsh) or `~/.bashrc` (bash). `~/.local/bin` has to come first, because Homebrew's Vim also installs a command called `rvim`.

   ```sh
   export PATH="$HOME/.local/bin:$PATH"
   ```

5. If you use Neovim, copy its configuration. If `~/.config/rvim` already exists, rename it first.

   ```sh
   cp -R ~/.config/nvim/ ~/.config/rvim
   ```

   At the first start, your plugin manager installs your plugins again in rust-neovim's own directory. If it does not do that by itself, run its install command. If you installed the plugin manager itself by hand (vim-plug, for example), install it again under `~/.local/share/rvim`.

   To try rust-neovim without copying anything, start it with `NVIM_APPNAME=nvim rvim`. It then uses all of Neovim's directories, including registers, marks, history, undo and swap files.

6. Open a new terminal and start it.

   ```sh
   rvim file.txt
   ```

   `rvim --version` prints `NVIM v0.12.6`, so that plugins recognize it as Neovim. If it prints `VIM - Vi IMproved`, your shell found Homebrew's Vim; check the `PATH` line.

**Update:** delete the old rust-neovim directory in `~/.local/opt`, then repeat steps 1 to 3. Your configuration and plugins stay.

**Going back to Neovim:** start `nvim` as before. rust-neovim does not change Neovim or its files, unless you start it with `NVIM_APPNAME=nvim`. To remove rust-neovim, delete its directory in `~/.local/opt`, the link `~/.local/bin/rvim` and the four `rvim` directories in the next table.

### Files and directories

Each editor has its own files, so nothing you do in one changes the other:

| What | Neovim | rust-neovim |
| :--- | :--- | :--- |
| Configuration | `~/.config/nvim` | `~/.config/rvim` |
| Plugins, and what they install (parsers, language servers) | `~/.local/share/nvim` | `~/.local/share/rvim` |
| Registers, marks and command history (the ShaDa file), undo and swap files, views, log | `~/.local/state/nvim` | `~/.local/state/rvim` |
| Cache | `~/.cache/nvim` | `~/.cache/rvim` |

- If your configuration names a directory such as `~/.config/nvim` itself, use `vim.fn.stdpath('config')` instead.
- `rvim --clean` starts without any configuration.
- A `~/.vimrc` is not read on its own. To use it, put this in `~/.config/rvim/init.vim`:

  ```vim
  set runtimepath^=~/.vim runtimepath+=~/.vim/after
  let &packpath = &runtimepath
  source ~/.vimrc
  ```

## What is new in v0.5.2

- Unsaved text could be lost when the editor was killed or crashed. After a command that changes many lines at once, such as `:%s`, `gggUG` or a plugin that replaces the whole buffer, the swap file could still name the old text, and `:recover` brought that back. Now the swap file has every change that was written to it. Files saved with `:w` were never affected.
- An error that happens while the swap or undo file is stored on the disk in the background is now reported before the editor counts that work as done.

Everything else is as in v0.5.1.

## What is new in v0.5.1

### Speed improvements

- Tree-sitter parses several files at the same time, on several CPU cores. A single file is not parsed faster. The 100 lines above and below the visible part of a file are highlighted before you scroll to them, in files of less than 16 MiB.
- Discarding the syntax tree of a large file could delay a key by 25 to 50 ms. Now it is 2 ms.
- Long searches with regular expressions now use several CPU cores too: `/`, `?`, `n`, `search()`, `:s`, `:g`, `:v`, `:vimgrep` and the count of matches. Short searches, and such patterns in files of 16 MiB and more, stay on one core.
- `:s` with plain text now skips the regular expression engine also when `'ignorecase'` is set.
- Completion is faster, both from a language server and from words in the buffers.
- The editor no longer waits until the disk has stored the swap file (while you type) or the undo file. The file itself is still on the disk before `:w` ends.
- Nonstop output in a `:terminal` delays keys much less: the editor looks for keys about every 4 ms. On macOS, the editor also handles keys with priority over other programs that use the whole processor, such as builds.

### Files that other programs change

- When another program changes an open file, the buffer shows the change, normally within a fraction of a second, also in hidden buffers. On network drives it can take 2 seconds. Normally only the changed lines are replaced, so marks, folds, the cursor and the undo history stay.
- A buffer with unsaved changes is not touched. The editor reports the conflict, and `:RvimConflict` lets you keep your text, take the file, merge or compare.
- `:set noautoread` turns this off. See `:help rvim-live`.

### Clipboard

- Every yank without a register name goes to the clipboard, and so does text that you select by dragging the mouse. No option and no other program is needed.
- `p` puts the text that was yanked, deleted or copied last, in the editor or in another program. Over SSH, `p` only knows the text of the editor; for text from outside, use the paste key of your terminal.
- Over SSH a yank goes to the clipboard of your own computer. Your terminal must allow this: the feature is called OSC 52, and not every terminal has it. In `tmux`, add `set -g set-clipboard on` to its configuration.
- If your configuration sets `'clipboard'`, yanks, deletes and `p` do what they do in Neovim with that value, still without a clipboard program. With `unnamedplus`, `dd` and `x` go to the clipboard too. To keep the registers and the clipboard apart, set it to an empty value:

  ```lua
  vim.o.clipboard = ''
  ```

  See `:help rvim-clipboard`.

### Other changes

- With `foldexpr=v:lua.vim.treesitter.foldexpr()`, a file could stay without folds until its first edit. This is fixed.
- A separate user interface, such as a graphical one, can disconnect from the editor and connect again at any time. It then receives the complete screen.
- The diagnostics on the screen could differ from what `vim.diagnostic.get()` returns when Lua's garbage collector ran code that set diagnostics at the same moment. This is fixed.
- There are new Lua modules for scripts: comments that follow their code (`vim.rvim.comments`, `rvim --comments`), restore points of a project (`vim.rvim.restore`), and sending text to AI sessions that work on the same repository (`vim.rvim.sessions`). They have no user interface yet.

## Differences from Neovim

- The clipboard and the handling of changed files, as described above, differ on purpose. With `--clean` or `-u NONE` both work as in Neovim.
- The API for plugins and the error messages are meant to be those of Neovim 0.12.6.
- In a few rare cases Neovim 0.12.6 does not always give the same result. rust-neovim does.

## Speed

These are medians, measured on a Mac mini (M4, macOS). In none of the 21 measurements is rust-neovim worse than Neovim 0.12.6. Ten of them are below; the [README](https://github.com/Sunwook-Hwang/rust-neovim#performance) has all 21.

- The v0.5.1 numbers are from builds made a few hours before the release, not from these packages. The machine was not always idle.
- The large configuration is written in Lua and uses Tree-sitter highlighting, but no third-party plugins.
- "While 20 files change" means that 20 open files are each rewritten 10 times a second while a `:terminal` prints nonstop.
- Completion uses a simulated language server.
- Yank and put: with this configuration Neovim starts a clipboard program for each yank and put. rust-neovim hands the text to the terminal, whose work is not counted.

With a large configuration:

| Milliseconds, lower is better | Neovim 0.12.6 | v0.5.0 | **v0.5.1** |
| :--- | ---: | ---: | ---: |
| Start with a file of 2,000 lines | 37.6 | 35.2 | 34.3 |
| Key in normal mode | 0.56 | 0.41 | 0.40 |
| Key in normal mode while 20 files change | 0.77 | 0.58 | 0.48 |
| Typing a character while 20 files change | 2.27 | 3.36 | 1.96 |
| Yank and put 500 lines | 13.6 | 12.0 | 1.53 |
| Completion with 3,000 language server entries | 9.55 | 9.80 | 3.54 |
| Search in 300,000 lines | 9.63 | 1.90 | 1.84 |
| `:%s` in 300,000 lines | 61.1 | 18.8 | 8.35 |
| Open a file of 50 MB | 131 | 18.5 | 18.7 |
| 10 MB of output in `:terminal` | 436 | 278 | 279 |

<details>
<summary>The same without a configuration</summary>

| Milliseconds, lower is better | Neovim 0.12.6 | v0.5.0 | **v0.5.1** |
| :--- | ---: | ---: | ---: |
| Start with a file of 2,000 lines | 23.6 | 19.5 | 19.3 |
| Key in normal mode | 0.17 | 0.10 | 0.10 |
| Key in normal mode while 20 files change | 0.26 | 0.19 | 0.17 |
| Typing a character while 20 files change | 1.30 | 1.25 | 1.15 |
| Yank and put 500 lines | 2.14 | 1.01 | 0.93 |
| Completion with 3,000 language server entries | 9.62 | 9.78 | 3.48 |
| Search in 300,000 lines | 11.4 | 2.20 | 1.66 |
| `:%s` in 300,000 lines | 38.5 | 5.58 | 5.44 |
| Open a file of 50 MB | 35.8 | 17.8 | 17.8 |
| 10 MB of output in `:terminal` | 439 | 278 | 276 |

</details>

Other measurements:

- `:vimgrep` with 300,000 results: 0.13 s (Neovim 6.9 s)
- typing a character in a Lua file of 60,000 lines with Tree-sitter highlighting: 1.7 ms (v0.5.0 3.3 ms; Neovim 3.5 ms). The slowest of 40 characters took 2.1 ms (v0.5.0 12.0 ms; Neovim 10.8 ms)
- showing six such files at once, until all are highlighted: 0.25 s (v0.5.0 0.81 s; Neovim 0.81 s)
- searching, `:s`, `:g`, `:v`, `:vimgrep` and counting matches in 300,000 lines, with ten kinds of patterns: 176 combinations. None is more than 3% slower than in Neovim, and 158 are at least 2.5 times as fast
- stopping to watch a folder for changes on macOS, as a language server client or a plugin does: median 0.001 ms (67 ms before this change; Neovim 87 to 226 ms)

## Known limits

- On Linux with Wayland, `p` can miss text that another program copied. `"+p` asks the clipboard itself.
- The editor can crash on a Markdown file with hundreds of nested quotes or lists.
- A plugin that calls `parser:parse()` inside an `on_bytes` callback makes a large `:s` slow (2.9 s, Neovim 0.3 s), because the tree is parsed again for each change. Highlighting and folding do not do that.
- Highlighting one file of 60,000 lines takes 0.165 s (v0.5.0 0.160 s, Neovim 0.152 s). You can type meanwhile: the slowest key takes 0.8 ms (v0.5.0 0.9 ms, Neovim 1.7 ms).
- While six large files are parsed at once, a key takes 0.15 ms (v0.5.0 0.09 ms, Neovim 0.21 ms).
- Some short commands are slower than in v0.5.0: 37 of 172 combinations of command and pattern by more than 3%. The largest difference is `:g` without a match in 300,000 lines, 1.5 ms instead of 1.1 ms. None is more than 3% slower than in Neovim.
- The colours of a line can change if a `'statuscolumn'` or decoration callback asks for the syntax of a different line while that line is drawn. Neovim has this fault too, but not in the same cells.
- An empty `nvim_win_call()` from Lua takes 1.2 times as long as in Neovim (0.12 µs against 0.10 µs), `nvim_buf_call()` 1.1 times.

## Files of this release

`SHA256SUMS` has the checksums, and `RELEASE.json` in each package has the source revision. The files with `debug` in their name contain debug symbols; you do not need them to use the editor.
