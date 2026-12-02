;; rvim/treesitter-query — Tree-sitter query file resolution, predicates/directives registry,
;; query overrides, linting, omnifunc completion, and query editor (`vim.treesitter.query.*`).

(require-builtin rvim/api)
(require-builtin rvim/treesitter)
(require-builtin rvim/string)
(require "rvim/treesitter-language")
(require "rvim/diagnostic")

(provide
  treesitter/query-add-directive
  treesitter/query-add-predicate
  treesitter/query-edit
  treesitter/query-get-files
  treesitter/query-lint
  treesitter/query-list-directives
  treesitter/query-list-predicates
  treesitter/query-omnifunc
  treesitter/query-set)

;; ── Built-in predicate and directive registries ──────────────────────────────

(define *predicate-handlers*
  (hash
    "eq?" #t
    "any-eq?" #t
    "lua-match?" #t
    "any-lua-match?" #t
    "match?" #t
    "any-match?" #t
    "vim-match?" #t
    "any-vim-match?" #t
    "contains?" #t
    "any-contains?" #t
    "any-of?" #t
    "has-ancestor?" #t
    "has-parent?" #t))

(define *directive-handlers*
  (hash
    "set!" #t
    "offset!" #t
    "gsub!" #t
    "trim!" #t))

;; Explicit query overrides set via `treesitter/query-set`: lang -> (query-name -> text)
(define *explicit-queries* (hash))

(define (opts-force? opts)
  (cond
    ((boolean? opts) opts)
    ((hash? opts) (if (hash-try-get opts "force") #t #f))
    (else #f)))

(define (treesitter/query-add-predicate name handler . rest)
  (let* ((opts (if (pair? rest) (car rest) #f))
         (force? (opts-force? opts)))
    (when (and (hash-contains? *predicate-handlers* name) (not force?))
      (error (string-append "Overriding existing predicate " name)))
    (set! *predicate-handlers* (hash-insert *predicate-handlers* name handler))
    void))

(define (treesitter/query-add-directive name handler . rest)
  (let* ((opts (if (pair? rest) (car rest) #f))
         (force? (opts-force? opts)))
    (when (and (hash-contains? *directive-handlers* name) (not force?))
      (error (string-append "Overriding existing directive " name)))
    (set! *directive-handlers* (hash-insert *directive-handlers* name handler))
    void))

(define (treesitter/query-list-predicates)
  (hash-keys->list *predicate-handlers*))

(define (treesitter/query-list-directives)
  (hash-keys->list *directive-handlers*))

;; ── Query override store (`vim.treesitter.query.set`) ────────────────────────

(define (treesitter/query-set lang query-name text)
  (let* ((existing (or (hash-try-get *explicit-queries* lang) (hash)))
         (updated (hash-insert existing query-name text)))
    (set! *explicit-queries* (hash-insert *explicit-queries* lang updated))
    void))

;; ── Query file resolution (`vim.treesitter.query.get_files`) ─────────────────

(define (to-list v)
  (cond
    ((list? v) v)
    ((vector? v) (vector->list v))
    (else '())))

(define (dedupe-list xs)
  (let loop ((rest xs) (seen (hash)) (acc '()))
    (if (null? rest)
        (reverse acc)
        (let ((x (car rest)))
          (if (hash-contains? seen x)
              (loop (cdr rest) seen acc)
              (loop (cdr rest) (hash-insert seen x #t) (cons x acc)))))))

(define (split-str s sep)
  (if (= (string-length s) 0)
      '()
      (split-many s sep)))

(define (join-lines xs)
  (if (null? xs)
      ""
      (let loop ((rest (cdr xs)) (acc (car xs)))
        (if (null? rest)
            acc
            (loop (cdr rest) (string-append acc "\n" (car rest)))))))

(define (split-lines s)
  (split-str s "\n"))

(define (read-file-lines path)
  (with-handler
    (lambda (_err) '())
    (to-list (nvim_call_function "readfile" (vector path)))))

(define (parse-inherits-modeline line)
  ;; Matches `^;+%s*inherits%s*:?%s*([a-z_,()]+)%s*$`
  (let ((m (string/match line "^;+%s*inherits%s*:?%s*([a-z_,()]+)%s*$")))
    (if (string? m) m #f)))

(define (is-extends-modeline? line)
  (string? (string/match line "^;+%s*extends%s*$")))

(define (treesitter/query-get-files lang query-name . rest)
  (let* ((is-included (and (pair? rest) (car rest)))
         (query-path (string-append "queries/" lang "/" query-name ".scm"))
         (lang-files (dedupe-list (to-list (nvim_get_runtime_file query-path #t)))))
    (if (null? lang-files)
        '()
        (let ((base-query #f)
              (extensions '())
              (base-langs '()))
          (for-each
            (lambda (filename)
              (let ((lines (read-file-lines filename))
                    (extension #f))
                (let loop ((ls lines))
                  (when (pair? ls)
                    (let ((line (car ls)))
                      (when (starts-with? line ";")
                        (let ((langlist (parse-inherits-modeline line)))
                          (cond
                            (langlist
                             (for-each
                               (lambda (incl)
                                 (let ((is-opt (and (>= (string-length incl) 2)
                                                    (starts-with? incl "(")
                                                    (ends-with? incl ")"))))
                                   (if is-opt
                                       (unless is-included
                                         (let ((inner (substring incl 1 (- (string-length incl) 1))))
                                           (if (equal? inner lang)
                                               (set! extension #t)
                                               (set! base-langs (append base-langs (list inner))))))
                                       (if (equal? incl lang)
                                           (set! extension #t)
                                           (set! base-langs (append base-langs (list incl)))))))
                               (split-str langlist ",")))
                            ((is-extends-modeline? line)
                             (set! extension #t))))
                        (loop (cdr ls))))))
                (cond
                  (extension (set! extensions (append extensions (list filename))))
                  ((not base-query) (set! base-query filename)))))
            lang-files)
          (let ((query-files '()))
            (for-each
              (lambda (bl)
                (set! query-files (append query-files (treesitter/query-get-files bl query-name #t))))
              base-langs)
            (when base-query
              (set! query-files (append query-files (list base-query))))
            (append query-files extensions))))))

;; ── Query linting (`vim.treesitter.query.lint`) ──────────────────────────────

(define *linter-ns* #f)
(define (get-linter-ns)
  (unless *linter-ns*
    (set! *linter-ns* (nvim_create_namespace "nvim.treesitter.query_linter")))
  *linter-ns*)

(define (guess-query-lang buf)
  (let ((filename (nvim_buf_get_name buf)))
    (if (or (not (string? filename)) (= (string-length filename) 0))
        #f
        (let* ((parts (split-str filename "/"))
               (n (length parts)))
          (if (>= n 2)
              (ts-get-lang (list-ref parts (- n 2)))
              #f)))))

;; `offset` is tree-sitter's byte offset; the result is a 0-based (line, byte column).
(define (offset->line-col text offset)
  (let* ((bytes (string->bytes text))
         (len (bytes-length bytes)))
    (let loop ((i 0) (line 0) (col 0))
      (if (or (>= i offset) (>= i len))
          (list line col)
          (if (= (bytes-ref bytes i) 10)
              (loop (+ i 1) (+ line 1) 0)
              (loop (+ i 1) line (+ col 1)))))))

(define (treesitter/query-lint buf . rest)
  (let* ((opts (if (and (pair? rest) (hash? (car rest))) (car rest) (hash)))
         (real-buf (if (= buf 0) (nvim_get_current_buf) buf))
         (ns (get-linter-ns)))
    (if (hash-try-get opts "clear")
        (begin
          (diagnostic/reset ns real-buf)
          void)
        (let* ((raw-langs (hash-try-get opts "langs"))
               (langs (cond
                        ((list? raw-langs) raw-langs)
                        ((vector? raw-langs) (vector->list raw-langs))
                        ((string? raw-langs) (list raw-langs))
                        (else
                         (let ((g (guess-query-lang real-buf)))
                           (if (string? g) (list g) '())))))
               (lines (to-list (nvim_buf_get_lines real-buf 0 -1 #f)))
               (text (join-lines lines))
               (diagnostics '()))
          (for-each
            (lambda (lang)
              (with-handler
                (lambda (_err) void)
                (let ((res (ts-query-parse-check lang text)))
                  (when (hash? res)
                    (let* ((off (or (hash-try-get res "offset") 0))
                           (msg (or (hash-try-get res "message") "Query error"))
                           (pos (offset->line-col text off))
                           (lnum (car pos))
                           (col (cadr pos)))
                      (set! diagnostics
                            (append diagnostics
                                    (list (hash "lnum" lnum
                                                "end_lnum" lnum
                                                "col" col
                                                "end_col" col
                                                "severity" 1
                                                "message" msg
                                                "source" lang)))))))))
            langs)
          (diagnostic/set ns real-buf diagnostics)
          void))))

;; ── Query omnifunc (`vim.treesitter.query.omnifunc`) ─────────────────────────

(define (string-contains-plain? haystack needle)
  (if (= (string-length needle) 0)
      #t
      (string-contains? haystack needle)))

(define (string-find-plain-pos haystack needle)
  (if (= (string-length needle) 0)
      1
      (let ((m (string/find haystack needle 1 #t)))
        (if (vector? m) (vector-ref m 0) #f))))

(define (treesitter/query-omnifunc findstart base)
  (if (= findstart 1)
      (let* ((line (nvim_get_current_line))
             (cursor (to-list (nvim_win_get_cursor 0)))
             (col (cadr cursor))
             ;; The cursor column is a byte column: cut by bytes, as `line:sub(1, col)`.
             (prefix (string/sub line 1 col))
             (m (string/find prefix "[\"#%-%w]*$")))
        (if (vector? m)
            (- (vector-ref m 0) 1)
            col))
      (let* ((buf (nvim_get_current_buf))
             (query-lang (guess-query-lang buf))
             (parser-info
               (if (string? query-lang)
                   (with-handler
                     (lambda (_err) #f)
                     (treesitter/language-inspect query-lang))
                   #f)))
        (if (not (hash? parser-info))
            -2
            (let ((items '()))
              (for-each
                (lambda (f)
                  (when (string-contains-plain? f base)
                    (set! items (append items (list (string-append f ":"))))))
                (to-list (or (hash-try-get parser-info "fields") '())))
              (for-each
                (lambda (p)
                  (let* ((text (string-append "#" p))
                         (pos (string-find-plain-pos text base)))
                    (when (and pos (<= pos 2))
                      (set! items (append items (list text)))))
                  (let* ((ntext (string-append "#not-" p))
                         (npos (string-find-plain-pos ntext base)))
                    (when (and npos (<= npos 2))
                      (set! items (append items (list ntext))))))
                (treesitter/query-list-predicates))
              (for-each
                (lambda (d)
                  (let* ((text (string-append "#" d))
                         (pos (string-find-plain-pos text base)))
                    (when (and pos (<= pos 2))
                      (set! items (append items (list text))))))
                (treesitter/query-list-directives))
              (let ((syms (hash-try-get parser-info "symbols")))
                (when (hash? syms)
                  (for-each
                    (lambda (sym)
                      (when (string-contains-plain? sym base)
                        (set! items (append items (list sym)))))
                    (hash-keys->list syms))))
              (hash "words" items "refresh" "always"))))))

;; ── Query live editor (`vim.treesitter.query.edit`) ──────────────────────────

(define (treesitter/query-edit . rest)
  (let* ((buf (nvim_get_current_buf))
         (arg-lang (if (and (pair? rest) (string? (car rest))) (car rest) #f))
         (lang (or arg-lang
                   (let ((ft (nvim_get_option_value "filetype" (hash "buf" buf))))
                     (if (and (string? ft) (> (string-length ft) 0))
                         (ts-get-lang ft)
                         #f)))))
    (unless (string? lang)
      (error (string-append "Failed to show query editor for buffer " (number->string buf) ": no language")))
    (nvim_command "60vnew")
    (let ((query-buf (nvim_get_current_buf)))
      (nvim_set_option_value "buftype" "nofile" (hash "buf" query-buf))
      (nvim_set_option_value "bufhidden" "wipe" (hash "buf" query-buf))
      (nvim_set_option_value "swapfile" #f (hash "buf" query-buf))
      (nvim_set_option_value "filetype" "query" (hash "buf" query-buf))
      (nvim_buf_set_name query-buf (string-append lang "/query_editor.scm"))
      #t)))
