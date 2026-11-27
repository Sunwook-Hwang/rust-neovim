;; Filetype registration, matching, option lookup & registry inspection (`rvim/filetype`),
;; backed by Rust `runtime_rs::filetype` and `rvim/api` (zero Lua bridge).

(require-builtin rvim/filetype-native as ft-native/)
(require-builtin rvim/api)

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

(define (merge-hash dst src)
  (if (not (hash? src))
      dst
      (let loop ((keys (hash-keys->list src)) (acc dst))
        (if (null? keys)
            acc
            (let ((k (car keys)))
              (loop (cdr keys) (hash-insert acc k (hash-get src k))))))))

(define (copy-hash h)
  (merge-hash (hash) h))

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
                                           (ft-native/filetype-match-user (hash "filename" name)))])
                             (when (and (string? ft) (> (string-length ft) 0))
                               (nvim_set_option_value "filetype" ft (hash "buf" buf))))))))))

(define (filetype-add! spec)
  (when (hash? spec)
    (let ((ext (or (hash-try-get spec "extension") (hash-try-get spec 'extension)))
          (fname (or (hash-try-get spec "filename") (hash-try-get spec 'filename)))
          (pat (or (hash-try-get spec "pattern") (hash-try-get spec 'pattern))))
      (when (hash? ext)
        (set! *ft-user-ext* (merge-hash *ft-user-ext* ext)))
      (when (hash? fname)
        (set! *ft-user-filename* (merge-hash *ft-user-filename* fname)))
      (when (hash? pat)
        (set! *ft-user-pattern* (merge-hash *ft-user-pattern* pat)))))
  (let ([ok (ft-native/filetype-add! spec)])
    (ensure-filetype-autocmd!)
    ok))

(define (filetype-match opts)
  (if (hash? opts)
      (let ([buf (or (hash-try-get opts "buf") (hash-try-get opts 'buf))])
        (if (and buf (integer? buf))
            (let* ([has-name (or (hash-try-get opts "filename") (hash-try-get opts 'filename))]
                   [has-contents (or (hash-try-get opts "contents") (hash-try-get opts 'contents))]
                   [with-name (if has-name
                                  opts
                                  (hash-insert opts "filename" (nvim_buf_get_name buf)))]
                   [with-contents (if has-contents
                                      with-name
                                      (hash-insert with-name "contents" (nvim_buf_get_lines buf 0 -1 #f)))])
              (ft-native/filetype-match with-contents))
            (ft-native/filetype-match opts)))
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
  (hash
    "extension" (copy-hash *ft-user-ext*)
    "filename" (copy-hash *ft-user-filename*)
    "pattern" (copy-hash *ft-user-pattern*)))
