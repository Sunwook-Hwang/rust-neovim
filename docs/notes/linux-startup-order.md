# Linux startup symbol order

## Problem
On Linux, rvim used about 6 MB more RSS than nvim 0.12.6 at startup. Most of the gap was
text pages. The kernel maps 64 KB around every text page fault (`fault_around_bytes`), and
rvim's startup code is scattered over a 6 MB text segment, so nearly all of it gets mapped.
The code that startup really runs is much smaller: 1.4 MB in the TUI client and 3.7 MB in
the `--embed` server.

## Change
`scripts/build-portable.sh linux-x86_64` runs `scripts/linux_startup_order.py` after
`cmake --install`:

1. Set `/sys/kernel/debug/fault_around_bytes` to 4096 (mount debugfs if needed), so a
   resident text page is a touched page. The old value is restored on exit.
2. Run the installed binary as a TUI in a pty with `--clean` and an isolated XDG/HOME: open
   a small Python file, move, insert, `<Esc>`. Read the resident `r-xp` pages of the client
   and of its `--embed` server from `/proc/PID/pagemap`.
3. Map pages to sized `nm -nS` text symbols: client-touched functions first, then
   server-only ones, in address order within each group.
4. Relink `bin/nvim` with the ninja link command plus
   `-B$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/gcc-ld -fuse-ld=lld
   -Wl,--symbol-ordering-file=<order> -Wl,--no-warn-symbol-ordering`.
5. Measure the ordered binary, regenerate the order, relink once more, and install it.

If the knob is not writable (the container is not `--privileged`), lld is missing, or any
step fails, the script prints a warning and keeps the unordered GNU ld binary. It never fails
the build. The Linux `docker run` commands in `docs/building.md` and the two Linux workflows
now pass `--privileged`.

## Measured
Hand prototype (same objects, relinked by hand; Linux x86_64, `--clean`, TUI tree =
client + server):

| | tree RSS | client text | server text |
|---|---|---|---|
| rvim, GNU ld | 36.6 MB | 4.50 MB | 5.72 MB |
| rvim, lld ordered | 32.4 MB | 1.75 MB | 4.24 MB |
| nvim 0.12.6 | 30.5 MB | | |

Package build on this branch (`build-portable.sh linux-x86_64`, colima amd64): the ordering
step adds 26 s. Touched pages with `fault_around_bytes = 4096`: GNU ld client 401 / server
885; after the final lld pass client 376 / server 873; 13819 ordered symbols.

RSS of the package on the MacBook Air, 1-CPU `fh-1cpu` container, 7 rounds with the editor
order rotated each round, p50 [min-max] MB. Unordered = the GNU ld `bin/nvim` from main
ff19f188 (same sources) in the same package. That colima runs amd64 under QEMU user mode,
so each process carries QEMU's translation cache and maps the guest binary `r--p`; compare
rows with each other, not with native Linux numbers.

| `--clean` | tree RSS | client nvim file | server nvim file |
|---|---|---|---|
| rvim unordered | 71.16 [69.07-71.31] | 5.73 | 7.34 |
| rvim ordered | 64.68 [64.59-66.72] | 3.05 | 5.61 |
| nvim 0.12.6 | 53.27 [53.17-53.32] | 2.28 | 6.60 |

With the real config (`cfg`, includes LSP children) the tree goes 276.0 to 272.9 MB (nvim
268.2): client file 5.73 to 3.05 MB, server 7.34 to 6.37 MB. The order is recorded with
`--clean`, so config-only server code stays scattered.

## Verification
- `tests/linux_startup_order_verify.py` (in `make test`, runs on macOS): pagemap parsing,
  the page set to symbol order mapping, the link command rewrite, and that
  `build-portable.sh` runs the script between `cmake --install` and packaging on Linux only.
- Full `build-portable.sh linux-x86_64` run in colima, RSS with `rss_probe.py` in a 1-CPU
  container, and a real edit with the package binary.
