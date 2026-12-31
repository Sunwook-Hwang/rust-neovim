# v0.5.0.1 Section A: Batched LSP completion conversion

Reduces main-thread work in `runtime/lua/vim/lsp/completion.lua` when converting large `textDocument/completion`
responses (e.g. 3,000 items) into Neovim `complete-items`, while keeping exact Neovim 0.12.6 parity.

**Changes (`runtime/lua/vim/lsp/completion.lua`, recorded in `third_party/neovim/UPSTREAM.toml`).**
- All upstream lines 1..1306 keep their exact line numbers via the `quick` table pattern (matching `vim/lsp/diagnostic.lua`),
  preserving upstream error line numbers (`files_themselves.lua`) and the `buf_handles` upvalue (`completion_items.lua`).
- `get_items(result)` skips the per-item `apply_defaults` loop when `result.itemDefaults == nil` and `result.items` is a table.
- `quick.to_complete_items(...)` (called at the top of `M._lsp_to_complete_items`):
  - Falls back to Neovim's original body untouched when the buffer defines user `convert`/`cmp`, when `vim.fn.matchfuzzypos`
    (or `vim.fn`/`vim.call`/`vim.str_byteindex`) was replaced relative to `vim.rvim.original`, when one of the functions that
    Neovim's body calls for each item was replaced (`vim.startswith`, `vim.list_contains`, `vim.tbl_get`, `vim.o`, `vim.opt`,
    `vim.api.nvim_get_option_value`; `tests/lsp_own_code_parity.py`), or when any item in the
    pre-scan is not a plain table with standard string fields (or contains NUL bytes / invalid `textEdit` ranges).
  - Parses `'completeopt'` (`fuzzy`, `nosort`), `'ignorecase'`, `'smartcase'`, and prefix case flags once per response.
  - Deduplicates fuzzy match targets across the response and scores them in a single `vim.fn.matchfuzzypos(unique, prefix)` call.
  - Pre-sizes `candidates`/`sort_keys`/`sort_scores` with `table.new`, avoids per-item `vim.tbl_get`/`string.format`/`{}`
    allocations, skips `string.gsub` on single-line `textEdit.newText`, and caches `vim.str_byteindex` prefixes per start character.
  - Precomputes sort keys and fuzzy scores once per candidate and sorts an index array `order = {1..n}` with `table.sort`,
    preserving the exact same comparison outcomes and therefore the exact unstable `table.sort` permutation on equal keys.
- `trigger()` avoids redundant full-list `vim.list_extend` copies when `matches` or `prev_matches` is empty.

**Tests:** `tests/lsp_completion_batch_parity.py` (registered in `Makefile`) checks differential parity against pinned
Neovim 0.12.6 across 3,000 items, equal-key sort order, `itemDefaults`, snippets, `filterText`, `textEdit`, `Color` kinds,
`convert`/`cmp` callbacks, and monkey-patched `vim.fn.matchfuzzypos`.
