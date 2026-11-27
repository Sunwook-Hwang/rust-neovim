;; rvim/builtin_ftplugins — Exported `v:steel.*` callbacks for upstream
;; `runtime/ftplugin/{lua,markdown,help,query}.lua` replacements in Steel mode.
;; Loaded once during `load_builtin_plugins()` at Steel startup.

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

(define (rvim-ft-lua-includeexpr fname)
  (let* ((mod (ft-str-replace-dot (if (string? fname) fname "")))
         (cwd (%ft.nvim_call_function "getcwd" '()))
         (candidates (list
                       (string-append mod ".lua")
                       (string-append mod "/init.lua")
                       (string-append cwd "/lua/" mod ".lua")
                       (string-append cwd "/lua/" mod "/init.lua"))))
    (let loop ((xs candidates))
      (cond
        ((null? xs) mod)
        ((ft-file-exists? (car xs)) (car xs))
        (else (loop (cdr xs)))))))

(define (rvim-ft-lua-omnifunc findstart _base)
  (if (equal? findstart 1) -1 '()))

(define (rvim-ft-ts-foldexpr . _args)
  "0")

(define (rvim-ft-ts-stop . _args)
  (%ft.ts-stop 0)
  (%ft.nvim_exec2 "unlet! b:ts_highlight | setlocal spelloptions-=noplainbuffer" (hash)))

(define (rvim-ft-query-omnifunc findstart _base)
  (if (equal? findstart 1) -1 '()))

(define (ft-startswith? s prefix)
  (let ((sl (string-length s))
        (pl (string-length prefix)))
    (and (>= sl pl) (equal? (substring s 0 pl) prefix))))

(define (ft-heading-line? ft line)
  (cond
    ((equal? ft "markdown")
     (and (> (string-length line) 1)
          (equal? (substring line 0 1) "#")))
    ((equal? ft "help")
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

(%ft.steel-export! "rvim_ft_lua_includeexpr" rvim-ft-lua-includeexpr)
(%ft.steel-export! "rvim_ft_lua_omnifunc" rvim-ft-lua-omnifunc)
(%ft.steel-export! "rvim_ft_ts_foldexpr" rvim-ft-ts-foldexpr)
(%ft.steel-export! "rvim_ft_ts_stop" rvim-ft-ts-stop)
(%ft.steel-export! "rvim_ft_query_omnifunc" rvim-ft-query-omnifunc)
(%ft.steel-export! "rvim_ft_show_toc" rvim-ft-show-toc)
(%ft.steel-export! "rvim_ft_jump_heading" rvim-ft-jump-heading)
(%ft.steel-export! "rvim_ft_help_runnable" rvim-ft-help-runnable)
