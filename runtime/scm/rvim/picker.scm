;; rvim/picker — Native Rust picker filtering, indexing, sorting, and parsing facade.

(require-builtin rvim/picker)

(provide
  picker/new
  picker/close
  picker/set-items!
  picker/query
  picker/get
  picker/matches
  picker/filter
  picker/sort-diagnostics
  picker/records
  picker/sanitize-labels
  picker/strip-prefix
  picker/parse-osc51
  picker/parse-vimgrep
  picker/read-preview
  picker-new
  picker-close
  picker-set-items
  picker-query
  picker-get
  picker-matches
  picker-filter
  picker-sort-diagnostics
  picker-records
  picker-sanitize-labels
  picker-strip-prefix
  picker-parse-osc51
  picker-parse-vimgrep
  picker-read-preview)

(define picker/new picker-new)
(define picker/close picker-close)
(define picker/set-items! picker-set-items)
(define picker/query picker-query)
(define picker/get picker-get)
(define picker/matches picker-matches)
(define picker/filter picker-filter)
(define picker/sort-diagnostics picker-sort-diagnostics)
(define picker/records picker-records)
(define picker/sanitize-labels picker-sanitize-labels)
(define picker/strip-prefix picker-strip-prefix)
(define picker/parse-osc51 picker-parse-osc51)
(define picker/parse-vimgrep picker-parse-vimgrep)
(define picker/read-preview picker-read-preview)
