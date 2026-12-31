# Working on rust-neovim

rust-neovim is Neovim 0.12.6 with an editing core written in Rust. Commands, editing, options and the Lua and
RPC API must behave as in Neovim 0.12.6. [docs/project.md](docs/project.md) describes the project.

## Build

[docs/building.md](docs/building.md) lists what must be installed.

```sh
cargo fetch --locked
make build            # the editor in build/reovim
make promote          # copies it to build/stable, which ./rvim starts
```

## Test

```sh
make test
```

It runs the Rust tests, `cargo fmt --check`, clippy and the scripts in `tests/`. Many of these compare the
editor with Neovim 0.12.6, which must be at `~/.local/opt/nvim-0.12.6/bin/nvim`; for another place, use
`make test ORACLE_NVIM=/path/to/nvim`. To run one script after `make rvi-bin`, take its line from the `test`
target of the [Makefile](Makefile).

- A fix comes with a test that fails without it. Add the test to the `test` target.
- After a change of a file in `runtime/`, run `python3 scripts/upstream_sync.py record PATH --reason R`.
- [docs/rust-boundary.md](docs/rust-boundary.md) lists where the code still meets C. `make test` fails when
  there is more `unsafe` code or more C names than the baselines in `docs/` allow.
