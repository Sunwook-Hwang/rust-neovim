#pragma once
#include "nvim/event/defs.h"
#include "nvim/reovim_event_runtime_defs.h"
typedef struct {
 const ReovimEventRuntimeHost *runtime;
 size_t uv;
 size_t uvstream;
 size_t fd;
 size_t fpos;
 size_t cb_data;
 size_t before_close_cb;
 size_t close_cb;
 size_t internal_close_cb;
 size_t close_cb_data;
 size_t internal_data;
 size_t pending_reqs;
 size_t events;
 size_t write_cb;
 size_t curmem;
 size_t maxmem;
 size_t closed;
 void (*tty_init)(uv_loop_t *,Stream *,int);
 void (*tty_restore)(Stream *);
 void (*log_closing)(Stream *);
 void (*log_unwritten)(Stream *,size_t);
 int file_type,pipe_type,tty_type;
 bool windows;
} ReovimStreamHost;
extern const ReovimStreamHost reovim_stream_host;
