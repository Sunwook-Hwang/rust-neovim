;; rvim/treesitter-query — Tree-sitter query file resolution, predicates/directives registry,
;; query overrides, linting, omnifunc completion, and query editor (`vim.treesitter.query.*`).

(require-builtin rvim/api)
(require-builtin rvim/treesitter)
(require-builtin rvim/string)
(require "rvim/treesitter-language")
(require "rvim/diagnostic")
(require "rvim/fs")
(require-builtin rvim/steel)
(require-builtin rvim/treesitter-nodes)

(provide
  treesitter/dev-inspect-tree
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
  (ts-query-set lang query-name text))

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
                           (col (cadr pos))
                           (end-col (+ col (or (hash-try-get res "byte-length") 0))))
                      (set! diagnostics
                            (append diagnostics
                                    (list (hash "lnum" lnum
                                                "end_lnum" lnum
                                                "col" col
                                                "end_col" end-col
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


;; ── Syntax tree inspector and query editor (`vim.treesitter.dev`) ────────────
;;
;; Ports `runtime/lua/vim/treesitter/dev.lua`. A node row from `ts-inspect-nodes` is
;; #(depth field label named sr sc er ec lang); a view is the vector of row indexes shown.

(define (dev/source buf)
  ;; The parser's text for a buffer: every line ends with a newline.
  (let ((lines (to-list (nvim_buf_get_lines buf 0 -1 #f))))
    (apply string-append (map (lambda (l) (string-append l "\n")) lines))))

;; Upstream keeps one parser per buffer (`parsers[buf]` in vim/treesitter.lua) until the buffer
;; unloads, and `get_parser(buf)` reuses it when the language cannot be determined. The dev
;; views record the language they parsed `buf` with.
(define *dev-buf-langs* (hash))

(define (dev/remember-lang! buf lang)
  (unless (hash-contains? *dev-buf-langs* buf)
    (nvim_create_autocmd "BufUnload"
      (hash "buffer" buf "once" #t
            "callback" (lambda (_ev)
                         (set! *dev-buf-langs* (hash-remove *dev-buf-langs* buf))
                         #f))))
  (set! *dev-buf-langs* (hash-insert *dev-buf-langs* buf lang)))

(define (dev/buf-lang buf lang)
  (or lang
      (let ((ft (nvim_get_option_value "filetype" (hash "buf" buf))))
        (if (and (string? ft) (> (string-length ft) 0))
            (or (ts-get-lang ft) ft)
            (hash-try-get *dev-buf-langs* buf)))))

;; Rows of `buf`'s tree, or #f when no parser exists for `lang`.
(define (dev/nodes buf lang)
  (let ((nodes (and lang
                    (with-handler
                      (lambda (_err) #f)
                      (ts-inspect-nodes (dev/source buf) lang)))))
    (when nodes (dev/remember-lang! buf lang))
    nodes))

(define (dev/buf-var buf name)
  (nvim_call_function "getbufvar" (vector buf name 0)))

(define (dev/close-win w)
  (if (and (int? w) (> w 0) (nvim_win_is_valid w))
      (begin (nvim_win_close w #t) #t)
      #f))

(define (dev/set-options! w b indent)
  (let ((wo (hash "win" w "scope" "local"))
        (bo (hash "buf" b)))
    (nvim_set_option_value "scrolloff" 5 wo)
    (nvim_set_option_value "wrap" #f wo)
    (nvim_set_option_value "foldmethod" "expr" wo)
    (nvim_set_option_value "foldexpr" "v:steel.rvim_ft_ts_foldexpr()" wo)
    (nvim_set_option_value "foldenable" #f wo)
    (nvim_set_option_value "foldlevel" 99 wo)
    (nvim_set_option_value "buflisted" #f bo)
    (nvim_set_option_value "buftype" "nofile" bo)
    (nvim_set_option_value "bufhidden" "wipe" bo)
    (nvim_set_option_value "filetype" "query" bo)
    (nvim_set_option_value "swapfile" #f bo)
    (when indent
      (nvim_set_option_value "shiftwidth" indent bo))))

(define (dev/row nodes i) (vector-ref nodes i))
(define (dev/depth nodes i) (vector-ref (dev/row nodes i) 0))
(define (dev/named? nodes i) (vector-ref (dev/row nodes i) 3))
(define (dev/range nodes i)
  (let ((r (dev/row nodes i)))
    (list (vector-ref r 4) (vector-ref r 5) (vector-ref r 6) (vector-ref r 7))))

(define (dev/view nodes anon)
  (let loop ((i (- (vector-length nodes) 1)) (acc '()))
    (cond
      ((< i 0) (list->vector acc))
      ((or anon (dev/named? nodes i)) (loop (- i 1) (cons i acc)))
      (else (loop (- i 1) acc)))))

(define (dev/view-pos view idx)
  (let loop ((i 0))
    (cond
      ((>= i (vector-length view)) #f)
      ((= (vector-ref view i) idx) i)
      (else (loop (+ i 1))))))

(define (dev/point<? r1 c1 r2 c2)
  (or (< r1 r2) (and (= r1 r2) (< c1 c2))))

;; `vim.treesitter.get_node({pos = {row, col}, include_anonymous = anon})`: the row index
;; `ts_node_descendant_for_point_range` (or its named variant) returns from the root.
(define (dev/node-at nodes row col anon)
  (let ((n (vector-length nodes)))
    (let descend ((node 0) (best 0))
      (let ((d (dev/depth nodes node)))
        (let loop ((j (+ node 1)))
          (if (or (>= j n) (<= (dev/depth nodes j) d))
              best
              (if (not (= (dev/depth nodes j) (+ d 1)))
                  (loop (+ j 1))
                  (let* ((r (dev/range nodes j))
                         (sr (list-ref r 0)) (sc (list-ref r 1))
                         (er (list-ref r 2)) (ec (list-ref r 3))
                         (empty (and (= sr er) (= sc ec))))
                    (cond
                      ((dev/point<? er ec row col) (loop (+ j 1)))
                      ((if empty
                           (dev/point<? er ec row col)
                           (not (dev/point<? row col er ec)))
                       (loop (+ j 1)))
                      ((dev/point<? row col sr sc) best)
                      (else (descend j (if (or anon (dev/named? nodes j)) j best))))))))))))

(define (dev/repeat s n)
  (if (> n 0) (string/rep s n) ""))

;; `TSTreeView:draw`: writes the view into `b` and returns each line's node text.
(define (dev/draw! b nodes view show-lang decor-ns)
  (nvim_set_option_value "modifiable" #t (hash "buf" b))
  (let* ((n (vector-length view))
         (texts '())
         (lines '())
         (lang-marks '()))
    (let loop ((i 0))
      (when (< i n)
        (let* ((row (dev/row nodes (vector-ref view i)))
               (depth (vector-ref row 0))
               (field (vector-ref row 1))
               (named (vector-ref row 3))
               (base (vector-ref row 2))
               (text (if (string? field) (string-append field ": " base) base))
               (next-depth (if (< (+ i 1) n) (dev/depth nodes (vector-ref view (+ i 1))) #f))
               (text (if (or (not next-depth) (<= next-depth depth))
                         (string-append
                           text
                           (dev/repeat ")" (+ (- depth (or next-depth 0)) (if named 1 0))))
                         text))
               (lang-str (if show-lang (string-append " " (vector-ref row 8)) ""))
               (line (string-append
                       (dev/repeat " " (* depth 2)) text " ; ["
                       (number->string (vector-ref row 4)) ", " (number->string (vector-ref row 5))
                       "] - [" (number->string (vector-ref row 6)) ", "
                       (number->string (vector-ref row 7)) "]" lang-str)))
          (set! texts (cons text texts))
          (set! lines (cons line lines))
          (when show-lang
            (set! lang-marks
                  (cons (list i (- (string/byte-len line) (string/byte-len lang-str))
                              (string/byte-len line))
                        lang-marks)))
          (loop (+ i 1)))))
    (nvim_buf_set_lines b 0 -1 #f (list->vector (reverse lines)))
    (nvim_buf_clear_namespace b decor-ns 0 -1)
    (for-each
      (lambda (m)
        (nvim_buf_set_extmark b decor-ns (list-ref m 0) (list-ref m 1)
          (hash "hl_group" "Title" "end_col" (list-ref m 2))))
      lang-marks)
    (nvim_set_option_value "modifiable" #f (hash "buf" b))
    (list->vector (reverse texts))))

(define (dev/cursor w)
  (to-list (nvim_win_get_cursor w)))

(define (treesitter/dev-inspect-tree . args)
  (let* ((opts (if (and (pair? args) (hash? (car args))) (car args) (hash)))
         (opt-lang (hash-try-get opts "lang"))
         (buf (nvim_get_current_buf))
         (win (nvim_get_current_win))
         (lang (dev/buf-lang buf opt-lang))
         (nodes (dev/nodes buf lang)))
    (if (not nodes)
        (nvim_echo
          (list (list (string-append "Failed to create TSTreeView for buffer "
                                     (number->string buf) ": no parser for lang \""
                                     (or lang "nil") "\"")
                      "WarningMsg"))
          #t (hash))
        (let ((ns (nvim_create_namespace "nvim.treesitter.dev_inspect"))
              (decor-ns (nvim_create_namespace "nvim.treesitter.dev"))
              (anon #f)
              (show-lang #f)
              (view #f)
              (texts #f))
          (dev/close-win (dev/buf-var buf "dev_inspect"))
          (let* ((w (or (hash-try-get opts "winid")
                        (begin
                          (nvim_command (or (hash-try-get opts "command") "60vnew"))
                          (nvim_get_current_win))))
                 (b (or (hash-try-get opts "bufnr") (nvim_win_get_buf w))))
            (when (hash-try-get opts "bufnr")
              (nvim_win_set_buf w b))
            (nvim_buf_set_var buf "dev_inspect" w)
            (nvim_buf_set_var b "dev_base" win)
            (nvim_buf_set_var b "disable_query_linter" #t)
            (dev/set-options! w b 2)
            (let* ((opt-title (hash-try-get opts "title"))
                   (bufname (nvim_buf_get_name buf))
                   (title (cond
                            ((string? opt-title) opt-title)
                            ((procedure? opt-title) (opt-title buf))
                            (else (string-append "Syntax tree for "
                                                 (or (fs/relpath "." bufname) bufname))))))
              (unless (string? title)
                (error "Window title must be a string"))
              (nvim_buf_set_name b title))
            (letrec
              ((redraw!
                 (lambda ()
                   (set! view (dev/view nodes anon))
                   (set! texts (dev/draw! b nodes view show-lang decor-ns))))
               ;; `set_inspector_cursor`: highlight and select the node under the source cursor.
               (sync-tree!
                 (lambda (pos)
              (nvim_buf_clear_namespace b ns 0 -1)
              (let* ((idx (dev/node-at nodes (car pos) (cadr pos) anon))
                     (i (dev/view-pos view idx)))
                (when i
                  (let* ((start (* (dev/depth nodes idx) 2))
                         (end (+ start (string/byte-len (vector-ref texts i)))))
                    (nvim_buf_set_extmark b ns i start (hash "end_col" end "hl_group" "Visual"))
                    (nvim_win_set_cursor w (list (+ i 1) 0)))))))
               (source-win
                 (lambda ()
                   (unless (nvim_win_is_valid win)
                     (set! win (vector-ref (nvim_call_function "win_findbuf" (vector buf)) 0)))
                   win))
               (map!
                 (lambda (lhs desc rhs)
                   (nvim_buf_set_keymap b "n" lhs (if (string? rhs) rhs "")
                     (if (string? rhs)
                         (hash "desc" desc "nowait" #t)
                         (hash "desc" desc "nowait" #t "callback" rhs))))))
            (redraw!)
            (let ((cur (dev/cursor win)))
              (sync-tree! (list (- (car cur) 1) (cadr cur))))
            (nvim_buf_clear_namespace buf ns 0 -1)
            (map! "<CR>" "Jump to the node under the cursor in the source buffer"
              (lambda ()
                (let* ((idx (vector-ref view (- (car (dev/cursor w)) 1)))
                       (r (dev/range nodes idx))
                       (sw (source-win)))
                  (nvim_set_current_win sw)
                  (nvim_win_set_cursor sw (list (+ (car r) 1) (cadr r))))))
            (map! "a" "Toggle anonymous nodes"
              (lambda ()
                (let* ((cur (dev/cursor w))
                       (col (cadr cur))
                       (cur-idx (let loop ((row (car cur)))
                                  (cond
                                    ((or (< row 1) (> row (vector-length view))) #f)
                                    ((dev/named? nodes (vector-ref view (- row 1)))
                                     (vector-ref view (- row 1)))
                                    (else (loop (- row 1)))))))
                  (set! anon (not anon))
                  (redraw!)
                  (when cur-idx
                    (let ((i (dev/view-pos view cur-idx)))
                      (when i
                        (nvim_win_set_cursor w (list (+ i 1) col))))))))
            (map! "I" "Toggle language display"
              (lambda ()
                (set! show-lang (not show-lang))
                (redraw!)))
            (map! "o" "Toggle query editor"
              (lambda ()
                (unless (dev/close-win (dev/buf-var buf "dev_edit"))
                  (treesitter/query-edit))))
            (map! "q" "Close language tree window" "<Cmd>wincmd c<CR>")
            (let ((group (nvim_create_augroup "nvim.treesitter.dev" (hash))))
              (nvim_create_autocmd "CursorMoved"
                (hash "group" group "buffer" b
                      "callback"
                      (lambda (_ev)
                        (if (not (nvim_buf_is_loaded buf))
                            #t
                            (begin
                              (set! w (nvim_get_current_win))
                              (nvim_buf_clear_namespace buf ns 0 -1)
                              (let* ((idx (vector-ref view (- (car (dev/cursor w)) 1)))
                                     (r (dev/range nodes idx))
                                     (lnum (list-ref r 0))
                                     (end-lnum (list-ref r 2))
                                     (sw (source-win))
                                     (top (nvim_call_function "line" (vector "w0" sw)))
                                     (bot (nvim_call_function "line" (vector "w$" sw))))
                                (nvim_buf_set_extmark buf ns lnum (list-ref r 1)
                                  (hash "end_row" end-lnum "end_col" (max 0 (list-ref r 3))
                                        "hl_group" "Visual"))
                                (cond
                                  ((and (< lnum top) (< end-lnum top))
                                   (nvim_win_set_cursor sw (list (+ end-lnum 1) 0)))
                                  ((and (> lnum bot) (> end-lnum bot))
                                   (nvim_win_set_cursor sw (list (+ lnum 1) 0)))))
                              #f)))))
              (nvim_create_autocmd "CursorMoved"
                (hash "group" group "buffer" buf
                      "callback"
                      (lambda (_ev)
                        (if (not (nvim_buf_is_loaded b))
                            #t
                            (let ((cur (dev/cursor 0)))
                              (sync-tree! (list (- (car cur) 1) (cadr cur)))
                              #f)))))
              (nvim_create_autocmd (vector "TextChanged" "InsertLeave")
                (hash "group" group "buffer" buf
                      "callback"
                      (lambda (_ev)
                        (if (not (nvim_buf_is_loaded b))
                            #t
                            (begin
                              (set! nodes (or (dev/nodes buf lang) nodes))
                              (redraw!)
                              #f)))))
              (nvim_create_autocmd "BufLeave"
                (hash "group" group "buffer" b
                      "callback"
                      (lambda (_ev)
                        (if (not (nvim_buf_is_loaded buf))
                            #t
                            (begin (nvim_buf_clear_namespace buf ns 0 -1) #f)))))
              (nvim_create_autocmd "BufLeave"
                (hash "group" group "buffer" buf
                      "callback"
                      (lambda (_ev)
                        (if (not (nvim_buf_is_loaded b))
                            #t
                            (begin (nvim_buf_clear_namespace b ns 0 -1) #f)))))
              (nvim_create_autocmd (vector "BufHidden" "BufUnload" "QuitPre")
                (hash "group" group "buffer" buf
                      "callback"
                      (lambda (_ev)
                        (if (> (vector-length (nvim_call_function "win_findbuf" (vector buf))) 1)
                            #f
                            (begin
                              (for-each dev/close-win
                                        (to-list (nvim_call_function "win_findbuf" (vector b))))
                              #t))))))
            void))))))

;; `update_editor_highlights`: marks the source captures named by the `@capture` under the
;; query editor cursor.
(define (dev/update-editor-highlights! query-win base-win lang edit-ns)
  (let* ((base-buf (nvim_win_get_buf base-win))
         (query-buf (nvim_win_get_buf query-win))
         (content (join-lines (to-list (nvim_buf_get_lines query-buf 0 -1 #f)))))
    (nvim_buf_clear_namespace base-buf edit-ns 0 -1)
    (let ((word (nvim_call_function "expand" (vector "<cword>")))
          (top (nvim_call_function "line" (vector "w0" base-win)))
          (bot (nvim_call_function "line" (vector "w$" base-win)))
          (root-lang (dev/buf-lang base-buf #f)))
      (when (and (equal? root-lang lang)
                 (> (string-length word) 1)
                 (equal? (substring word 0 1) "@"))
        (let ((name (substring word 1 (string-length word)))
              (caps (with-handler
                      (lambda (_err) #f)
                      (ts-query-captures-in-rows lang content (dev/source base-buf)
                                                 (- top 1) bot))))
          (when (vector? caps)
            (for-each
              (lambda (c)
                (when (equal? (vector-ref c 0) name)
                  (nvim_buf_set_extmark base-buf edit-ns (vector-ref c 1) (vector-ref c 2)
                    (hash "end_row" (vector-ref c 3) "end_col" (vector-ref c 4)
                          "hl_group" "Visual"
                          "virt_text" (list (list name "DiagnosticVirtualTextHint"))))))
              (vector->list caps))))))))

(define (treesitter/query-edit . rest)
  (let* ((arg-lang (if (and (pair? rest) (string? (car rest))) (car rest) #f))
         (buf (nvim_get_current_buf))
         (win (nvim_get_current_win))
         (cmd "60vnew")
         (edit-ns (nvim_create_namespace "nvim.treesitter.dev_edit")))
    (dev/close-win (dev/buf-var buf "dev_edit"))
    ;; If the inspector is open, place the editor above it.
    (let* ((base-win (dev/buf-var buf "dev_base"))
           (base-buf (and (int? base-win) (> base-win 0) (nvim_win_get_buf base-win)))
           (inspect-win (and base-buf (dev/buf-var base-buf "dev_inspect"))))
      (when (and base-buf (int? inspect-win) (> inspect-win 0) (nvim_win_is_valid inspect-win))
        (nvim_set_current_win inspect-win)
        (set! buf base-buf)
        (set! win base-win)
        (set! cmd "new")))
    (nvim_command cmd)
    (let ((lang (dev/buf-lang buf arg-lang)))
      (unless (dev/nodes buf lang)
        (error (string-append "Failed to show query editor for buffer " (number->string buf)
                              ": no parser for lang \"" (or arg-lang "nil") "\"")))
      (let* ((query-win (nvim_get_current_win))
             (query-buf (nvim_win_get_buf query-win))
             (group (nvim_create_augroup "nvim.treesitter.dev_edit" (hash))))
        (nvim_buf_set_var buf "dev_edit" query-win)
        (nvim_set_option_value "omnifunc" "v:steel.rvim_ft_query_omnifunc" (hash "buf" query-buf))
        (dev/set-options! query-win query-buf #f)
        ;; omnifunc guesses the language from the containing folder.
        (nvim_buf_set_name query-buf (string-append lang "/query_editor.scm"))
        (nvim_create_autocmd (vector "TextChanged" "InsertLeave")
          (hash "group" group "buffer" query-buf
                "desc" "Update query editor diagnostics when the query changes"
                "callback" (lambda (_ev)
                             (treesitter/query-lint query-buf (hash "langs" lang "clear" #f))
                             #f)))
        (nvim_create_autocmd (vector "TextChanged" "InsertLeave" "CursorMoved" "BufEnter")
          (hash "group" group "buffer" query-buf
                "desc" "Update query editor highlights when the cursor moves"
                "callback" (lambda (_ev)
                             (when (nvim_win_is_valid win)
                               (dev/update-editor-highlights! query-win win lang edit-ns))
                             #f)))
        (nvim_create_autocmd "BufLeave"
          (hash "group" group "buffer" query-buf
                "desc" "Clear highlights when leaving the query editor"
                "callback" (lambda (_ev) (nvim_buf_clear_namespace buf edit-ns 0 -1) #f)))
        (nvim_create_autocmd "BufLeave"
          (hash "group" group "buffer" buf
                "desc" "Clear the query editor highlights when leaving the source buffer"
                "callback" (lambda (_ev)
                             (if (not (nvim_buf_is_loaded query-buf))
                                 #t
                                 (begin (nvim_buf_clear_namespace query-buf edit-ns 0 -1) #f)))))
        (nvim_create_autocmd (vector "BufHidden" "BufUnload")
          (hash "group" group "buffer" buf "once" #t
                "desc" "Close the editor window when the source buffer is hidden or unloaded"
                "callback" (lambda (_ev) (dev/close-win query-win) #f)))
        (nvim_buf_set_lines query-buf 0 -1 #f
          (vector ";; Write queries here (see $VIMRUNTIME/queries/ for examples)."
                  ";; Move cursor to a capture (\"@foo\") to highlight matches in the source buffer."
                  ";; Completion for grammar nodes is available (:help compl-omni)"
                  ""
                  ""))
        (nvim_command "normal! G")
        (nvim_command "startinsert")
        #t))))

(define (dev/command-args args)
  (if (and (string? args) (> (string-length args) 0)) args #f))

;; `:InspectTree [lang]`, with `<mods>` and `<count>` building the split command.
(define (dev/inspect-tree-command args mods count)
  (let ((opts (hash "lang" (dev/command-args args))))
    (treesitter/dev-inspect-tree
      (if (or (> (string-length mods) 0) (not (= count 0)))
          (hash-insert opts "command"
                       (string-append mods " " (if (= count 0) "" (number->string count))
                                      (if (> (string-length mods) 0) "new" "vnew")))
          opts))))

(define (dev/edit-query-command args)
  (treesitter/query-edit (dev/command-args args))
  void)

(steel-export! 'rvim_ts_inspect_tree dev/inspect-tree-command)
(steel-export! 'rvim_ts_edit_query dev/edit-query-command)
