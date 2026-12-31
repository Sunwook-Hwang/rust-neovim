# Contributing

[docs/building.md](docs/building.md) lists what you need to build rust-neovim. Then:

```sh
cargo fetch --locked        # downloads the Rust crates
make build && make promote  # ./rvim starts the result
make test                   # Rust tests, fmt, clippy and the comparison with Neovim
```

`make test` needs Neovim 0.12.6 at `~/.local/opt/nvim-0.12.6/bin/nvim`, or `make test ORACLE_NVIM=/path/to/nvim`.

- Every change needs a test that fails without it. A test in `tests/` runs when the [Makefile](Makefile) names it.
- rust-neovim behaves like Neovim 0.12.6. If your change makes a difference, say so in the pull request.
- After a change to a file of Neovim in `runtime/`, put a short notice of the change into the file and run
  `python3 scripts/upstream_sync.py record PATH --reason "..."` (PATH without `runtime/`).
- If you take over code from another project, keep its copyright notice and add it to [NOTICE](NOTICE).
- You may use AI agents. You are responsible for the change: read it and run the tests before you send it.
- Report a vulnerability as [SECURITY.md](SECURITY.md) says, not in an issue.

Your contribution is under the license of the file you change, see [NOTICE](NOTICE).
