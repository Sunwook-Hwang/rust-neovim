;; rvim/builtin_ftplugins — Exported `v:steel.*` callbacks for upstream
;; `runtime/ftplugin/{lua,markdown,help,query}.lua` replacements in Steel mode.
;; Loaded once during `load_builtin_plugins()` at Steel startup.

(provide rvim/builtin-ftplugins-register!)

;; Prefixed so this unit binds its own globals. Plain requires here clobbered the
;; user config's bindings to the same builtins.
(require-builtin rvim/api as %ft.)
(require-builtin rvim/steel as %ft.)
(require-builtin rvim/treesitter as %ft.)

(define (ft-seq->list x)
  (if (vector? x) (vector->list x) x))

(define (ft-str-replace-dot s)
  (list->string
    (map (lambda (ch) (if (equal? ch #\.) #\/ ch))
         (string->list s))))

(define (ft-file-exists? path)
  (equal? (%ft.nvim_call_function "filereadable" (list path)) 1))

(define (ft-dir-exists? path)
  (equal? (%ft.nvim_call_function "isdirectory" (list path)) 1))

(define (ft-find-lua-root bufname)
  (if (or (not (string? bufname)) (equal? bufname ""))
      #f
      (let loop ((dir (%ft.nvim_call_function "fnamemodify" (list bufname ":p:h"))))
        (cond
          ((or (not (string? dir)) (equal? dir "")) #f)
          ((ft-dir-exists? (string-append dir "/lua")) dir)
          (else
           (let ((parent (%ft.nvim_call_function "fnamemodify" (list dir ":h"))))
             (if (or (not (string? parent)) (equal? parent dir))
                 #f
                 (loop parent))))))))

(define (ft-find-in-rtp mod)
  (let loop ((rtps (ft-seq->list (%ft.nvim_list_runtime_paths))))
    (if (null? rtps)
        #f
        (let* ((base (string-append (car rtps) "/lua/" mod))
               (p1 (string-append base ".lua"))
               (p2 (string-append base "/init.lua")))
          (cond
            ((ft-file-exists? p1) p1)
            ((ft-file-exists? p2) p2)
            (else (loop (cdr rtps))))))))

(define (rvim-ft-lua-includeexpr fname)
  (let* ((mod (ft-str-replace-dot (if (string? fname) fname "")))
         (bufname (%ft.nvim_buf_get_name 0))
         (root (or (ft-find-lua-root bufname)
                   (%ft.nvim_call_function "getcwd" '())))
         (candidates (list
                       (string-append mod ".lua")
                       (string-append mod "/init.lua")
                       (string-append root "/lua/" mod ".lua")
                       (string-append root "/lua/" mod "/init.lua"))))
    (let loop ((xs candidates))
      (cond
        ((null? xs) (or (ft-find-in-rtp mod) mod))
        ((ft-file-exists? (car xs)) (car xs))
        (else (loop (cdr xs)))))))

(define (rvim-ft-lua-omnifunc findstart base)
  (%ft.nvim_call_function "luaeval"
    (list "vim.lua_omnifunc(_A[1], _A[2])" (list findstart base))))

(define (rvim-ft-ts-foldexpr . args)
  (let ((lnum (if (and (not (null? args)) (integer? (car args)))
                  (car args)
                  (%ft.nvim_get_vvar "lnum")))
        (minlines (%ft.nvim_get_option_value "foldminlines" (hash "win" 0)))
        (nestmax (%ft.nvim_get_option_value "foldnestmax" (hash "win" 0)))
        (ft (%ft.nvim_get_option_value "filetype" (hash "buf" 0))))
    (%ft.ts-foldexpr lnum minlines nestmax ft)))

(define (rvim-ft-ts-stop . _args)
  (%ft.ts-stop 0)
  (%ft.nvim_exec2 "unlet! b:ts_highlight | setlocal spelloptions-=noplainbuffer" (hash)))

(define (ft-query-word-char? ch)
  (let ((c (char->integer ch)))
    (or (and (>= c 65) (<= c 90))
        (and (>= c 97) (<= c 122))
        (and (>= c 48) (<= c 57))
        (equal? c 95)
        (equal? c 34)
        (equal? c 35)
        (equal? c 45))))

(define (ft-str-find-plain hay needle)
  (let ((hlen (string-length hay))
        (nlen (string-length needle)))
    (cond
      ((equal? nlen 0) 0)
      ((> nlen hlen) #f)
      (else
       (let loop ((i 0))
         (cond
           ((> (+ i nlen) hlen) #f)
           ((equal? (substring hay i (+ i nlen)) needle) i)
           (else (loop (+ i 1)))))))))

(define (ft-query-quote-anon raw)
  (let* ((len (string-length raw))
         (inner (if (and (>= len 2)
                         (equal? (substring raw 0 1) "\"")
                         (equal? (substring raw (- len 1) len) "\""))
                    (substring raw 1 (- len 1))
                    raw)))
    (string-append
      "\""
      (apply string-append
        (map (lambda (ch)
               (cond
                 ((equal? ch #\") "\\\"")
                 ((equal? ch #\\) "\\\\")
                 ((equal? ch #\newline) "\\n")
                 ((equal? ch #\return) "\\r")
                 ((equal? ch #\tab) "\\t")
                 (else (list->string (list ch)))))
             (string->list inner)))
      "\"")))

(define ft-ts-builtin-predicates
  '("eq?" "any-eq?" "lua-match?" "any-lua-match?" "match?" "any-match?"
    "vim-match?" "any-vim-match?" "contains?" "any-contains?" "any-of?"
    "has-ancestor?" "has-parent?"))

(define ft-ts-builtin-directives
  '("set!" "offset!" "gsub!" "trim!"))

(define (ft-guess-query-lang)
  (let ((filename (%ft.nvim_buf_get_name 0)))
    (if (or (not (string? filename)) (equal? filename ""))
        #f
        (let ((dir (%ft.nvim_call_function "fnamemodify" (list filename ":p:h:t"))))
          (if (or (not (string? dir)) (equal? dir ""))
              #f
              (or (%ft.ts-get-lang dir) dir))))))

(define (rvim-ft-query-omnifunc findstart base)
  (if (equal? findstart 1)
      (let* ((line (%ft.nvim_get_current_line))
             (col (cadr (ft-seq->list (%ft.nvim_win_get_cursor 0))))
             (prefix (substring line 0 (min col (string-length line))))
             (chars (string->list prefix)))
        (let loop ((idx (length chars)))
          (if (and (> idx 0) (ft-query-word-char? (list-ref chars (- idx 1))))
              (loop (- idx 1))
              idx)))
      (let ((lang (ft-guess-query-lang)))
        (if (not lang)
            -2
            (let ((info (with-handler (lambda (_err) #f)
                          (%ft.ts-language-inspect lang))))
              (if (not info)
                  -2
                  (let* ((pat (if (string? base) base ""))
                         (items '()))
                    (for-each
                      (lambda (f)
                        (when (ft-str-find-plain f pat)
                          (set! items (cons (string-append f ":") items))))
                      (ft-seq->list (hash-get info "fields")))
                    (for-each
                      (lambda (p)
                        (let* ((t1 (string-append "#" p))
                               (f1 (ft-str-find-plain t1 pat))
                               (t2 (string-append "#not-" p))
                               (f2 (ft-str-find-plain t2 pat)))
                          (when (and f1 (<= f1 1))
                            (set! items (cons t1 items)))
                          (when (and f2 (<= f2 1))
                            (set! items (cons t2 items)))))
                      ft-ts-builtin-predicates)
                    (for-each
                      (lambda (d)
                        (let* ((t (string-append "#" d))
                               (f (ft-str-find-plain t pat)))
                          (when (and f (<= f 1))
                            (set! items (cons t items)))))
                      ft-ts-builtin-directives)
                    (for-each
                      (lambda (sym)
                        (let* ((named (hash-get (hash-get info "symbols") sym))
                               (text (if named sym (ft-query-quote-anon sym))))
                          (when (ft-str-find-plain text pat)
                            (set! items (cons text items)))))
                      (hash-keys->list (hash-get info "symbols")))
                    (hash "words" (reverse items) "refresh" "always"))))))))

(define (ft-startswith? s prefix)
  (let ((sl (string-length s))
        (pl (string-length prefix)))
    (and (>= sl pl) (equal? (substring s 0 pl) prefix))))

(define (ft-heading-line? ft line)
  (cond
    ((equal? ft "markdown")
     (and (> (string-length line) 1)
          (equal? (substring line 0 1) "#")))
    ((or (equal? ft "help") (equal? ft "checkhealth"))
     (or (ft-startswith? line "====")
         (ft-startswith? line "----")))
    (else #f)))

(define (ft-collect-headings buf ft)
  (let ((lines (ft-seq->list (%ft.nvim_buf_get_lines buf 0 -1 #f))))
    (let loop ((xs lines) (lnum 1) (acc '()))
      (if (null? xs)
          (reverse acc)
          (let ((line (car xs)))
            (if (ft-heading-line? ft line)
                (loop (cdr xs) (+ lnum 1)
                      (cons (hash "bufnr" buf "lnum" lnum "text" line) acc))
                (loop (cdr xs) (+ lnum 1) acc)))))))

(define (rvim-ft-show-toc ft)
  (let* ((buf (%ft.nvim_get_current_buf))
         (items (ft-collect-headings buf ft)))
    (when (not (null? items))
      (%ft.nvim_call_function "setloclist" (list 0 items " "))
      (%ft.nvim_exec2 "lopen" (hash)))))

(define (rvim-ft-jump-heading ft dir)
  (let* ((buf (%ft.nvim_get_current_buf))
         (cur (car (ft-seq->list (%ft.nvim_win_get_cursor 0))))
         (items (ft-collect-headings buf ft))
         (lnums (map (lambda (it) (hash-get it "lnum")) items)))
    (define target
      (if (> dir 0)
          (let loop ((xs lnums))
            (cond
              ((null? xs) #f)
              ((> (car xs) cur) (car xs))
              (else (loop (cdr xs)))))
          (let loop ((xs (reverse lnums)))
            (cond
              ((null? xs) #f)
              ((< (car xs) cur) (car xs))
              (else (loop (cdr xs)))))))
    (when target
      (%ft.nvim_win_set_cursor 0 (list target 0)))))

(define (rvim-ft-help-runnable . _args)
  (%ft.nvim_notify "No code block found" 2 (hash)))

(define (rvim/builtin-ftplugins-register!)
  (%ft.steel-export! "rvim_ft_lua_includeexpr" rvim-ft-lua-includeexpr)
  (%ft.steel-export! "rvim_ft_lua_omnifunc" rvim-ft-lua-omnifunc)
  (%ft.steel-export! "rvim_ft_ts_foldexpr" rvim-ft-ts-foldexpr)
  (%ft.steel-export! "rvim_ft_ts_stop" rvim-ft-ts-stop)
  (%ft.steel-export! "rvim_ft_query_omnifunc" rvim-ft-query-omnifunc)
  (%ft.steel-export! "rvim_ft_show_toc" rvim-ft-show-toc)
  (%ft.steel-export! "rvim_ft_jump_heading" rvim-ft-jump-heading)
  (%ft.steel-export! "rvim_ft_help_runnable" rvim-ft-help-runnable))
