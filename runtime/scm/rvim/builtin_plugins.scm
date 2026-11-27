;; rvim/builtin_plugins — Native Steel replacements for upstream
;; `runtime/plugin/{man,net,osc52,shada,spellfile}.lua` in Steel startup mode.
;; Loaded automatically during `load_plugins()` when initialized from a `.scm`
;; config so those 5 runtime `.lua` files are never executed.

(require-builtin rvim/api)
(require-builtin rvim/stdlib-native)
(require-builtin rvim/system)
(require-builtin rvim/schedule-native)

(define *bp-esc* (string (integer->char 27)))

(define (bp-g-try-get name default)
  (with-handler (lambda (_e) default)
    (nvim_get_var name)))

(define (bp-g-exists? name)
  (with-handler (lambda (_e) #f)
    (nvim_get_var name)
    #t))

(define (bp-hash-get h key default)
  (if (and (hash? h) (hash-contains? h key))
      (hash-get h key)
      default))

(define (bp-truthy? v)
  (and (not (equal? v #f))
       (not (void? v))
       (not (equal? v 0))
       (not (equal? v ""))))

(define (bp-endswith? s suffix)
  (let ((sl (string-length s))
        (xl (string-length suffix)))
    (and (>= sl xl)
         (equal? (substring s (- sl xl) sl) suffix))))

(define (bp-startswith? s prefix)
  (let ((sl (string-length s))
        (pl (string-length prefix)))
    (and (>= sl pl)
         (equal? (substring s 0 pl) prefix))))

(define (bp-split-lines s)
  (let ((len (string-length s)))
    (define (loop i start acc)
      (cond
        ((= i len)
         (reverse (cons (substring s start len) acc)))
        ((equal? (substring s i (+ i 1)) "\n")
         (loop (+ i 1) (+ i 1) (cons (substring s start i) acc)))
        (else
         (loop (+ i 1) start acc))))
    (loop 0 0 '())))

;; ---------------------------------------------------------------------------
;; 1. plugin/man.lua
;; ---------------------------------------------------------------------------
(define (bp-register-man)
  (unless (bp-g-exists? "loaded_man")
    (nvim_set_var "loaded_man" #t)

    (define (man-open-args fargs)
      (let* ((args (if (list? fargs) fargs '()))
             (argv (cons "man" args))
             (res (with-handler (lambda (_e) #f)
                    (system-run argv (hash "text" #t)))))
        (if (and (hash? res) (= (bp-hash-get res "code" 1) 0))
            (let* ((out (bp-hash-get res "stdout" ""))
                   (lines (bp-split-lines out))
                   (buf (nvim_create_buf #t #t)))
              (nvim_buf_set_lines buf 0 -1 #f lines)
              (nvim_set_option_value "filetype" "man" (hash "buf" buf))
              (nvim_set_option_value "buftype" "nofile" (hash "buf" buf))
              (nvim_set_option_value "modifiable" #f (hash "buf" buf))
              (nvim_set_current_buf buf))
            (nvim_notify
              (string-append "man: failed to open manpage"
                             (if (and (hash? res) (string? (bp-hash-get res "stderr" #f)))
                                 (string-append ": " (bp-hash-get res "stderr" ""))
                                 ""))
              4
              (hash)))))

    (nvim_create_user_command
      "Man"
      (lambda (params)
        (if (bp-truthy? (bp-hash-get params "bang" #f))
            (begin
              (nvim_set_option_value "filetype" "man" (hash "buf" 0))
              (nvim_set_option_value "buftype" "nofile" (hash "buf" 0))
              (nvim_set_option_value "modifiable" #f (hash "buf" 0)))
            (man-open-args (bp-hash-get params "fargs" '()))))
      (hash
        "bang" #t
        "bar" #t
        "range" #t
        "addr" "other"
        "nargs" "*"))

    (let ((augroup (nvim_create_augroup "nvim.man" (hash "clear" #t))))
      (nvim_create_autocmd
        "BufReadCmd"
        (hash
          "group" augroup
          "pattern" "man://*"
          "nested" #t
          "callback" (lambda (params)
                       (let* ((m (bp-hash-get params "match" ""))
                              (page (if (bp-startswith? m "man://")
                                        (substring m 6 (string-length m))
                                        m)))
                         (man-open-args (list page))))))
      (nvim_create_autocmd
        "BufWinEnter"
        (hash
          "group" augroup
          "pattern" "man://*"
          "callback" (lambda (_params) void))))))

;; ---------------------------------------------------------------------------
;; 2. plugin/net.lua
;; ---------------------------------------------------------------------------
(define (bp-register-net)
  (unless (bp-g-exists? "loaded_nvim_net_plugin")
    (nvim_set_var "loaded_nvim_net_plugin" #t)

    (define (strip-query-frag url)
      (let ((len (string-length url)))
        (let loop ((i 0))
          (if (= i len)
              url
              (let ((ch (substring url i (+ i 1))))
                (if (or (equal? ch "?") (equal? ch "#"))
                    (substring url 0 i)
                    (loop (+ i 1))))))))

    (define (archive-kind url)
      (let ((p (strip-query-frag url)))
        (cond
          ((or (bp-endswith? p ".tar.gz")
               (bp-endswith? p ".tar.bz2")
               (bp-endswith? p ".tar.xz")
               (bp-endswith? p ".txz")
               (bp-endswith? p ".tar"))
           "tar")
          ((bp-endswith? p ".zip") "zip")
          (else #f))))

    (define (curl-fetch url outpath on-done)
      (let* ((base (list "curl" "--silent" "--show-error" "--fail" "--location" "--retry" "3"))
             (argv (if (string? outpath)
                       (append base (list "--output" outpath url))
                       (append base (list url)))))
        (system-run
          argv
          (hash "text" #t)
          (lambda (res)
            (schedule
              (lambda ()
                (if (= (bp-hash-get res "code" 1) 0)
                    (on-done #f (bp-hash-get res "stdout" ""))
                    (on-done (bp-hash-get res "stderr" "curl failed") #f))))))))

    (let ((augroup (nvim_create_augroup "nvim.net.remotefile" (hash "clear" #t)))
          (url-patterns (list "http://*" "https://*")))
      (nvim_create_autocmd
        "BufReadCmd"
        (hash
          "group" augroup
          "pattern" url-patterns
          "desc" "Edit remote files (:edit https://example.com)"
          "callback"
          (lambda (ev)
            (if (not (= (nvim_call_function "executable" (list "curl")) 1))
                (nvim_notify "vim.net.request: curl not found" 3 (hash))
                (let* ((url (bp-hash-get ev "file" ""))
                       (buf (bp-hash-get ev "buf" 0))
                       (kind (archive-kind url)))
                  (nvim_notify (string-append "Fetching " url " …") 2 (hash))
                  (if kind
                      (let ((tmpfile (nvim_call_function "tempname" '())))
                        (curl-fetch
                          url
                          tmpfile
                          (lambda (err _body)
                            (if err
                                (nvim_notify (string-append "Failed to fetch " url ": " err) 4 (hash))
                                (begin
                                  (nvim_call_function
                                    (if (equal? kind "zip") "zip#Browse" "tar#Browse")
                                    (list tmpfile))
                                  (nvim_set_option_value "modified" #f (hash "buf" buf))
                                  (nvim_set_option_value "buftype" "nofile" (hash "buf" buf))
                                  (nvim_notify (string-append "Loaded " url) 2 (hash)))))))
                      (curl-fetch
                        url
                        #f
                        (lambda (err body)
                          (if err
                              (nvim_notify (string-append "Failed to fetch " url ": " err) 4 (hash))
                              (begin
                                (nvim_buf_set_lines buf 0 -1 #f (bp-split-lines (or body "")))
                                (with-handler (lambda (_e) void)
                                  (nvim_exec_autocmds "BufRead" (hash "group" "filetypedetect" "buffer" buf)))
                                (nvim_set_option_value "modified" #f (hash "buf" buf))
                                (nvim_set_option_value "buftype" "nofile" (hash "buf" buf))
                                (nvim_notify (string-append "Loaded " url) 2 (hash))))))))))))
      (nvim_create_autocmd
        "FileReadCmd"
        (hash
          "group" augroup
          "pattern" url-patterns
          "desc" "Read remote files (:read https://example.com)"
          "callback"
          (lambda (ev)
            (if (not (= (nvim_call_function "executable" (list "curl")) 1))
                (nvim_notify "vim.net.request: curl not found" 3 (hash))
                (let ((url (bp-hash-get ev "file" ""))
                      (buf (bp-hash-get ev "buf" 0)))
                  (nvim_notify (string-append "Fetching " url " …") 2 (hash))
                  (curl-fetch
                    url
                    #f
                    (lambda (err body)
                      (if (or err (not (string? body)))
                          (nvim_notify (string-append "Failed to fetch " url ": " (or err "")) 4 (hash))
                          (let ((start (nvim_call_function "line" (list "'["))))
                            (nvim_buf_set_lines buf start start #t (bp-split-lines body))
                            (nvim_notify (string-append "Loaded " url) 2 (hash))))))))))))))

;; ---------------------------------------------------------------------------
;; 3. plugin/osc52.lua
;; ---------------------------------------------------------------------------
(define (bp-register-osc52)
  (define (has-tty-ui?)
    (let ((uis (nvim_list_uis)))
      (let loop ((xs (if (list? uis) uis '())))
        (cond
          ((null? xs) #f)
          ((equal? (bp-hash-get (car xs) "stdout_tty" #f) #t) #t)
          (else (loop (cdr xs)))))))

  (define (osc52-disabled?)
    (let ((tf (bp-g-try-get "termfeatures" #f)))
      (and (hash? tf)
           (hash-contains? tf "osc52")
           (equal? (hash-get tf "osc52") #f))))

  (define (osc52-already-set?)
    (let ((tf (bp-g-try-get "termfeatures" #f)))
      (and (hash? tf)
           (hash-contains? tf "osc52")
           (not (void? (hash-get tf "osc52"))))))

  (define (set-termfeatures-osc52! val)
    (let* ((tf (bp-g-try-get "termfeatures" (hash)))
           (base (if (hash? tf) tf (hash)))
           (updated (if (void? val)
                        (hash-remove base "osc52")
                        (hash-insert base "osc52" val))))
      (nvim_set_var "termfeatures" updated)))

  (let ((augroup (nvim_create_augroup "nvim.osc52" (hash "clear" #t))))
    (nvim_create_autocmd
      "UIEnter"
      (hash
        "group" augroup
        "desc" "Enable OSC 52 feature flag if a supporting TUI is attached"
        "callback"
        (lambda (_ev)
          (when (and (not (osc52-disabled?)) (has-tty-ui?))
            (set-termfeatures-osc52! void)
            (nvim_create_autocmd
              "TermResponse"
              (hash
                "group" augroup
                "nested" #t
                "callback"
                (lambda (ev)
                  (let* ((data (bp-hash-get ev "data" (hash)))
                         (resp (bp-hash-get data "sequence" ""))
                         (da1 (if (string? resp) (osc52-da1-supports? resp) void)))
                    (if (not (void? da1))
                        (begin
                          (when (and da1 (not (osc52-already-set?)))
                            (set-termfeatures-osc52! #t))
                          #t)
                        (let ((ms (if (string? resp) (osc52-xtgettcap-ms-supports? resp) void)))
                          (if (not (void? ms))
                              (begin
                                (when (and ms (not (osc52-already-set?)))
                                  (set-termfeatures-osc52! #t))
                                #t)
                              #f)))))))
            (nvim_ui_send (string-append *bp-esc* "[c"))))))
    (nvim_create_autocmd
      "UILeave"
      (hash
        "group" augroup
        "desc" "Reset OSC 52 feature flag if no TUIs are attached"
        "callback"
        (lambda (_ev)
          (when (and (not (osc52-disabled?)) (not (has-tty-ui?)))
            (set-termfeatures-osc52! void)))))))

;; ---------------------------------------------------------------------------
;; 4. plugin/shada.lua
;; ---------------------------------------------------------------------------
(define (bp-register-shada)
  (unless (bp-truthy? (bp-g-try-get "loaded_shada_plugin" #f))
    (nvim_set_var "loaded_shada_plugin" 1)

    (let ((augroup (nvim_create_augroup "nvim.shada" (hash "clear" #t)))
          (patterns (list "*.shada" "*.shada.tmp.[a-z]")))
      (define (def-shada-autocmd events handler)
        (nvim_create_autocmd
          events
          (hash
            "group" augroup
            "pattern" patterns
            "callback"
            (lambda (ev)
              (let ((cmdarg (nvim_get_vvar "cmdarg")))
                (when (and (string? cmdarg) (> (string-length cmdarg) 0))
                  (error "++opt not supported")))
              (handler ev)))))

      (define (read-shada-strings file)
        (let ((raw (nvim_call_function "readfile" (list file "B"))))
          (nvim_call_function "shada#get_strings" (list raw))))

      (def-shada-autocmd
        "BufReadCmd"
        (lambda (ev)
          (let ((buf (bp-hash-get ev "buf" 0))
                (lines (read-shada-strings (bp-hash-get ev "file" ""))))
            (nvim_buf_set_lines buf 0 -1 #f lines)
            (nvim_set_option_value "filetype" "shada" (hash "buf" buf)))))

      (def-shada-autocmd
        "FileReadCmd"
        (lambda (ev)
          (let ((buf (bp-hash-get ev "buf" 0))
                (lines (read-shada-strings (bp-hash-get ev "file" "")))
                (lnum (nvim_call_function "line" (list "'["))))
            (nvim_buf_set_lines buf lnum lnum #t lines))))

      (def-shada-autocmd
        "BufWriteCmd"
        (lambda (ev)
          (let* ((buf (bp-hash-get ev "buf" 0))
                 (buflines (nvim_buf_get_lines 0 0 -1 #f))
                 (bin (nvim_call_function "shada#get_binstrings" (list buflines)))
                 (ret (nvim_call_function "writefile" (list bin (bp-hash-get ev "file" "") "b"))))
            (when (= ret 0)
              (nvim_set_option_value "modified" #f (hash "buf" buf))))))

      (def-shada-autocmd
        (list "FileWriteCmd" "FileAppendCmd")
        (lambda (ev)
          (let* ((l1 (nvim_call_function "line" (list "'[")))
                 (l2 (nvim_call_function "line" (list "']")))
                 (lo (if (< l1 l2) l1 l2))
                 (hi (if (> l1 l2) l1 l2))
                 (lines (nvim_call_function "getline" (list lo hi)))
                 (bin (nvim_call_function "shada#get_binstrings" (list lines)))
                 (flags (if (equal? (bp-hash-get ev "event" "") "FileAppendCmd") "ab" "b")))
            (nvim_call_function "writefile" (list bin (bp-hash-get ev "file" "") flags)))))

      (def-shada-autocmd
        "SourceCmd"
        (lambda (ev)
          (let ((escaped (nvim_call_function "fnameescape" (list (bp-hash-get ev "file" "")))))
            (nvim_cmd (hash "cmd" "rshada" "args" (list escaped)) (hash))))))))

;; ---------------------------------------------------------------------------
;; 5. plugin/spellfile.lua
;; ---------------------------------------------------------------------------
(define (bp-register-spellfile)
  (unless (bp-g-exists? "loaded_spellfile_plugin")
    (nvim_set_var "loaded_spellfile_plugin" #t)

    (let ((augroup (nvim_create_augroup "nvim.spellfile" (hash "clear" #t))))
      (nvim_create_autocmd
        "SpellFileMissing"
        (hash
          "group" augroup
          "desc" "Download missing spell files when setting spelllang"
          "callback"
          (lambda (ev)
            (let ((lang (bp-hash-get ev "match" "")))
              (nvim_notify
                (string-append "spellfile: missing spell file for '" lang "'")
                2
                (hash)))))))))

(bp-register-man)
(bp-register-net)
(bp-register-osc52)
(bp-register-shada)
(bp-register-spellfile)
