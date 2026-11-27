;; rvim/secure — Pure Steel implementation of `vim.secure.{read,trust}`
;; sharing the exact `$XDG_STATE_HOME/nvim/trust` database format with Lua
;; (zero Lua bridge).

(require-builtin rvim/api)
(require-builtin rvim/string)
(require "rvim/fn")
(require "rvim/fs")
(require "rvim/uv")

(provide
  secure/read
  secure/trust)

(define (trust-db-path)
  (string-append (fn/stdpath "state") "/trust"))

(define (read-trust-db)
  (let ((path (trust-db-path)))
    (with-handler
      (lambda (_err) (hash))
      (let ((contents (fs/read-file path)))
        (if (or (not contents) (void? contents))
            (hash)
            (let loop ((lines (split-many contents "\n")) (acc (hash)))
              (if (null? lines)
                  acc
                  (let* ((line (car lines))
                         (m (string/match line "^(%S+) (.+)$")))
                    (if (and m (vector? m))
                        (loop (cdr lines) (hash-insert acc (vector-ref m 1) (vector-ref m 0)))
                        (loop (cdr lines) acc))))))))))

(define (write-trust-db trust)
  (let* ((dir (fn/stdpath "state"))
         (_ (with-handler (lambda (_e) #f) (fn/call "mkdir" dir "p")))
         (ks (hash-keys->list trust))
         (lines (map (lambda (p) (string-append (hash-get trust p) " " p "\n")) ks))
         (body (apply string-append lines)))
    (fs/write-file (trust-db-path) body)))

(define (compute-hash fullpath)
  (if (= (fn/call "isdirectory" fullpath) 1)
      (list #t "directory")
      (with-handler
        (lambda (_err) (list void void))
        (let ((contents (fs/read-file fullpath)))
          (if (or (not contents) (void? contents))
              (list void void)
              (list contents (fn/call "sha256" contents)))))))

(define (resolve-realpath p)
  (with-handler
    (lambda (_err) void)
    (let ((rp (uv/fs-realpath (fs/normalize p))))
      (if (or (not rp) (void? rp)) void rp))))

(define (secure/read path)
  (let ((fullpath (resolve-realpath path)))
    (if (void? fullpath)
        void
        (let ((trust (read-trust-db)))
          (if (and (hash-contains? trust fullpath)
                   (equal? (hash-get trust fullpath) "!"))
              void
              (let* ((ch (compute-hash fullpath))
                     (contents (car ch))
                     (h (cadr ch)))
                (if (void? contents)
                    void
                    (if (and (hash-contains? trust fullpath)
                             (equal? (hash-get trust fullpath) h))
                        contents
                        void))))))))

(define (secure/trust opts)
  (let* ((action (hash-get opts "action"))
         (has-path? (hash-contains? opts "path"))
         (has-buf? (hash-contains? opts "bufnr")))
    (unless (or (equal? action "allow") (equal? action "deny") (equal? action "remove"))
      (error "action must be \"allow\", \"deny\", or \"remove\""))
    (when (and has-path? has-buf?)
      (error "\"path\" and \"bufnr\" are mutually exclusive"))
    (let ((fullpath
            (cond
              (has-path? (resolve-realpath (hash-get opts "path")))
              (has-buf?
               (let ((bn (nvim_buf_get_name (hash-get opts "bufnr"))))
                 (if (= (string-length bn) 0)
                     'no-file
                     (resolve-realpath bn))))
              (else (error "one of \"path\" or \"bufnr\" is required")))))
      (cond
        ((equal? fullpath 'no-file)
         (list #f "buffer is not associated with a file"))
        ((void? fullpath)
         (list #f (string-append "invalid path: " (to-string (if has-path? (hash-get opts "path") "")))))
        (else
         (let ((trust (read-trust-db)))
           (cond
             ((equal? action "allow")
              (let* ((ch (compute-hash fullpath))
                     (contents (car ch))
                     (h (cadr ch)))
                (if (void? contents)
                    (list #f (string-append "could not read path: " fullpath))
                    (begin
                      (write-trust-db (hash-insert trust fullpath h))
                      (list #t fullpath)))))
             ((equal? action "deny")
              (write-trust-db (hash-insert trust fullpath "!"))
              (list #t fullpath))
             ((equal? action "remove")
              (write-trust-db (hash-remove trust fullpath))
              (list #t fullpath)))))))))
