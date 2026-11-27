;; OSC 52 clipboard facade (`rvim/clipboard`), backed by Rust `runtime_rs::plugins::osc52`.

(require-builtin rvim/stdlib-native)

(provide
  osc52-copy
  osc52-copy-sequence
  osc52-parse-paste)

(define (osc52-copy reg)
  (lambda (lines)
    (osc52-send (osc52-copy-sequence reg lines))))
