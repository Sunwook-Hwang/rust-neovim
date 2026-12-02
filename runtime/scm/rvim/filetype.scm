;; Filetype registration, matching, option lookup & registry inspection (`rvim/filetype`),
;; backed by Rust `runtime_rs::filetype` and `rvim/api` (zero Lua bridge).

(require-builtin rvim/filetype-native as ft-native/)
(require-builtin rvim/api)
(require-builtin rvim/string)

(provide filetype-add!
         filetype-match
         filetype-known
         filetype-get-option
         filetype-inspect)

(define filetype-known ft-native/filetype-known)

(define *filetype-autocmd-installed* (box #f))
(define *ft-option-cache* (hash))
(define *ft-autocmd-count* -1)

;; Track user-registered rules for `filetype-inspect`
(define *ft-user-ext* (hash))
(define *ft-user-filename* (hash))
(define *ft-user-pattern* (hash))

;; Track Steel callback rules (not representable in the native Rust string-rule table)
(define *ft-cb-ext* (hash))
(define *ft-cb-filename* (hash))
(define *ft-cb-pattern* (hash))

(define (merge-hash dst src)
  (if (not (hash? src))
      dst
      (let loop ((keys (hash-keys->list src)) (acc dst))
        (if (null? keys)
            acc
            (let ((k (car keys)))
              (loop (cdr keys) (hash-insert acc k (hash-get src k))))))))

(define (callback-rule? v)
  (or (function? v)
      (and (pair? v) (function? (car v)))
      (and (vector? v) (> (vector-length v) 0) (function? (vector-ref v 0)))))

(define (extract-cb-fn v)
  (cond
    ((function? v) v)
    ((pair? v) (car v))
    ((vector? v) (vector-ref v 0))
    (else #f)))

(define (split-rules src)
  (if (not (hash? src))
      (list #f (hash))
      (let loop ((keys (hash-keys->list src)) (native (hash)) (cbs (hash)))
        (if (null? keys)
            (list native cbs)
            (let* ((k (car keys))
                   (v (hash-get src k)))
              (if (callback-rule? v)
                  (loop (cdr keys) native (hash-insert cbs k v))
                  (loop (cdr keys) (hash-insert native k v) cbs)))))))

(define (path-basename name)
  (let ((idx (string/find name "/[^/]*$")))
    (if (and idx (vector? idx))
        (string/sub name (+ (vector-ref idx 0) 1))
        name)))

(define (path-extension name)
  (let* ((base (path-basename name))
         (idx (string/find base "%.[^.]*$")))
    (if (and idx (vector? idx))
        (string/sub base (+ (vector-ref idx 0) 1))
        #f)))

(define (invoke-ft-callback cb path buf run-on-detect?)
  (let ((res (cb path (if (and buf (integer? buf)) buf 0))))
    (cond
      ((and (string? res) (> (string-length res) 0)) res)
      ((and (pair? res) (string? (car res)) (> (string-length (car res)) 0))
       (when (and run-on-detect? (pair? (cdr res)) (function? (cadr res)))
         ((cadr res) (if (and buf (integer? buf)) buf 0)))
       (car res))
      ((and (vector? res) (> (vector-length res) 0)
            (string? (vector-ref res 0)) (> (string-length (vector-ref res 0)) 0))
       (when (and run-on-detect? (> (vector-length res) 1) (function? (vector-ref res 1)))
         ((vector-ref res 1) (if (and buf (integer? buf)) buf 0)))
       (vector-ref res 0))
      (else #f))))

(define (match-callback-rules name buf run-on-detect?)
  (if (not (and (string? name) (> (string-length name) 0)))
      #f
      (let* ((base (path-basename name))
             (ext (path-extension name))
             (hit
              (or (and (hash-contains? *ft-cb-filename* name)
                       (invoke-ft-callback (extract-cb-fn (hash-get *ft-cb-filename* name))
                                           name buf run-on-detect?))
                  (and (hash-contains? *ft-cb-filename* base)
                       (invoke-ft-callback (extract-cb-fn (hash-get *ft-cb-filename* base))
                                           name buf run-on-detect?))
                  (and ext
                       (hash-contains? *ft-cb-ext* ext)
                       (invoke-ft-callback (extract-cb-fn (hash-get *ft-cb-ext* ext))
                                           name buf run-on-detect?)))))
        (if hit
            hit
            (let loop ((pats (hash-keys->list *ft-cb-pattern*)))
              (if (null? pats)
                  #f
                  (let* ((pat (car pats))
                         (m (string/match name pat)))
                    (if (and m (not (void? m)))
                        (let ((r (invoke-ft-callback (extract-cb-fn (hash-get *ft-cb-pattern* pat))
                                                     name buf run-on-detect?)))
                          (if r r (loop (cdr pats))))
                        (loop (cdr pats))))))))))

(define (ensure-filetype-autocmd!)
  (unless (unbox *filetype-autocmd-installed*)
    (set-box! *filetype-autocmd-installed* #t)
    (let ([group (nvim_create_augroup "filetypedetect" (hash "clear" #f))])
      (nvim_create_autocmd
        (vector "BufRead" "BufNewFile")
        (hash "group" group
              "pattern" "*"
              "callback" (lambda (ev)
                           (let* ([buf (or (hash-try-get ev "buf") 0)]
                                  [name (nvim_buf_get_name buf)]
                                  [ft (and (string? name)
                                           (> (string-length name) 0)
                                           (or (match-callback-rules name buf #t)
                                               (ft-native/filetype-match-user (hash "filename" name))))])
                             (when (and (string? ft) (> (string-length ft) 0))
                               (nvim_set_option_value "filetype" ft (hash "buf" buf))))))))))

(define (filetype-add! spec)
  (if (not (hash? spec))
      (let ([ok (ft-native/filetype-add! spec)])
        (ensure-filetype-autocmd!)
        ok)
      (let* ((ext (or (hash-try-get spec "extension") (hash-try-get spec 'extension)))
             (fname (or (hash-try-get spec "filename") (hash-try-get spec 'filename)))
             (pat (or (hash-try-get spec "pattern") (hash-try-get spec 'pattern)))
             (ext-sp (split-rules ext))
             (fn-sp (split-rules fname))
             (pat-sp (split-rules pat))
             (native-spec (hash))
             (native-spec (if (car ext-sp) (hash-insert native-spec "extension" (car ext-sp)) native-spec))
             (native-spec (if (car fn-sp) (hash-insert native-spec "filename" (car fn-sp)) native-spec))
             (native-spec (if (car pat-sp) (hash-insert native-spec "pattern" (car pat-sp)) native-spec)))
        (when (hash? ext)
          (set! *ft-user-ext* (merge-hash *ft-user-ext* ext))
          (set! *ft-cb-ext* (merge-hash *ft-cb-ext* (cadr ext-sp))))
        (when (hash? fname)
          (set! *ft-user-filename* (merge-hash *ft-user-filename* fname))
          (set! *ft-cb-filename* (merge-hash *ft-cb-filename* (cadr fn-sp))))
        (when (hash? pat)
          (set! *ft-user-pattern* (merge-hash *ft-user-pattern* pat))
          (set! *ft-cb-pattern* (merge-hash *ft-cb-pattern* (cadr pat-sp))))
        (let ([ok (ft-native/filetype-add! native-spec)])
          (ensure-filetype-autocmd!)
          ok))))

(define (filetype-match opts)
  (if (hash? opts)
      (let* ([buf (or (hash-try-get opts "buf") (hash-try-get opts 'buf))]
             [has-name (or (hash-try-get opts "filename") (hash-try-get opts 'filename))]
             [has-contents (or (hash-try-get opts "contents") (hash-try-get opts 'contents))])
        (when (and (not buf) (not has-name) (not has-contents))
          (error "At least one of \"buf\", \"filename\", or \"contents\" must be given"))
        (let* ([eff-name (cond
                           ((string? has-name) has-name)
                           ((and buf (integer? buf)) (nvim_buf_get_name buf))
                           (else #f))]
               [cb-hit (match-callback-rules eff-name buf #f)])
          (if cb-hit
              cb-hit
              (if (and buf (integer? buf))
                  (let* ([with-name (if has-name
                                        opts
                                        (hash-insert opts "filename" (nvim_buf_get_name buf)))]
                         [with-contents (if has-contents
                                            with-name
                                            (hash-insert with-name "contents" (nvim_buf_get_lines buf 0 -1 #f)))])
                    (ft-native/filetype-match with-contents))
                  (ft-native/filetype-match opts)))))
      (ft-native/filetype-match opts)))

(define (filetype-get-option filetype option)
  (let* ((aus (nvim_get_autocmds (hash "event" "FileType")))
         (au-count (cond
                     ((list? aus) (length aus))
                     ((vector? aus) (vector-length aus))
                     (else 0))))
    (unless (= au-count *ft-autocmd-count*)
      (set! *ft-option-cache* (hash))
      (set! *ft-autocmd-count* au-count))
    (let ((ft-map (if (hash-contains? *ft-option-cache* filetype)
                      (hash-get *ft-option-cache* filetype)
                      (hash))))
      (if (hash-contains? ft-map option)
          (hash-get ft-map option)
          (let ((val (nvim_get_option_value option (hash "filetype" filetype))))
            (set! *ft-option-cache*
                  (hash-insert *ft-option-cache* filetype (hash-insert ft-map option val)))
            val)))))

(define (filetype-inspect)
  (let ((builtins (ft-native/filetype-inspect-builtins)))
    (hash
      "extension" (merge-hash (hash-get builtins "extension") *ft-user-ext*)
      "filename" (merge-hash (hash-get builtins "filename") *ft-user-filename*)
      "pattern" (merge-hash *ft-user-pattern* (hash-get builtins "pattern")))))
