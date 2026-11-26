;; rvim/wait — Exact `vim.wait` facade backed by Rust `runtime_rs::wait`.
;; `(wait-until timeout-ms [predicate [interval-ms [fast-only]]])`
;; Returns `#(#t)` on truthy predicate, `#(#f -1)` on timeout, `#(#f -2)` on interrupt.

(require-builtin rvim/wait)

(provide
  wait-until
  wait)
