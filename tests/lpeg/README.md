# LPeg compatibility

Run the unmodified LPeg 1.1.0 tests from the archive pinned in
`upstream/neovim/cmake.deps/deps.txt`. The verifier checks the SHA-256 of
`test.lua`. It uses the C locale and resolves the suite's `require('re')`
through the editor's `vim.re`. Both binaries run the suite against their own
`require('lpeg')`.

```sh
python3 tests/lpeg/verify.py \
  --official-test /tmp/lpeg-1.1.0/test.lua \
  --reference /path/to/rvi-with-c-lpeg --reference-runtime /path/to/reference/runtime \
  --candidate /path/to/rvi-with-rust-lpeg --candidate-runtime /path/to/candidate/runtime
```

Both binaries must also reproduce `editor_cases.golden.json` byte for byte.
The golden was recorded from C LPeg 1.1.0 on Rust main `32b4afaa`. It covers
`vim.re` captures and binary strings, glob matches and non-matches, and
the LSP watcher registration's include and exclude patterns, event kind filtering,
duplicate suppression, notification ordering, and cancellation. It also covers
LuaJIT-specific numeric coercion, exact error strings, the pattern metatable,
accumulator context, and the lifetime of Lua values captured by patterns.

## CMake code generation

Configure a C baseline and a Rust build in separate directories, then generate
the API dispatch header and its sibling outputs through both `nlua0` modules.

```sh
for build in build/baseline build/reovim; do
  cmake --build "$build" --target src/nvim/auto/api/private/dispatch_wrappers.generated.h
done
rvi --clean --headless -l tests/lpeg/verify_codegen.lua build/baseline build/reovim
```

The generated headers must match byte for byte. The test decodes both
MessagePack files before comparing them because Lua's table traversal order
can change the byte order of map entries.
