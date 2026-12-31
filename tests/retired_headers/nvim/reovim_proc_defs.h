#pragma once
#include "nvim/event/libuv_proc.h"
#include "nvim/os/pty_proc.h"
#include "nvim/reovim_rstream_defs.h"
typedef struct {
 const ReovimRStreamHost *read;
 size_t uv_process;
 size_t kind;
 size_t loop_;
 size_t data;
 size_t pid;
 size_t status;
 size_t refcount;
 size_t exit_signal;
 size_t stopped_time;
 size_t argv;
 size_t input;
 size_t out;
 size_t err;
 size_t cb;
 size_t internal_exit_cb;
 size_t internal_close_cb;
 size_t closed;
 size_t detach;
 size_t events;
 size_t fwd_err;
 bool *tearing_down;
 int *exit_delay;
 bool *got_int;
 bool *exiting;
 Loop *main_loop;
 uint64_t *ui_channel;
 int *ui_status;
 int (*pty_spawn)(PtyProc *);
 void (*pty_close)(PtyProc *);
 void (*pty_close_master)(PtyProc *);
 void (*pty_flush)(PtyProc *);
 void (*pty_teardown)(Loop *);
 void (*tree_kill)(int,int);
 void (*coverage)(void);
 void (*log)(Proc *,int);
 void (*os_exit)(int);
 void (*preserve_exit)(void);
 int uv_kind,pty_kind,term_signal,kill_signal,hup_signal;
 bool windows;
} ReovimProcHost;
extern const ReovimProcHost reovim_proc_host;
