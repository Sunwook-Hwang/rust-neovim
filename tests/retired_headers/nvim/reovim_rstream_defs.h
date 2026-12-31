#pragma once
#include "nvim/reovim_stream_defs.h"
typedef struct {
 const ReovimStreamHost *stream;
 size_t did_eof;
 size_t want_read;
 size_t pending_read;
 size_t paused_full;
 size_t buffer;
 size_t read_pos;
 size_t write_pos;
 size_t uvbuf;
 size_t read_cb;
 size_t num_bytes;
 size_t handle_type,block_size;
 void (*fill_buf)(uv_buf_t *,char *,size_t);
 intptr_t (*file_read)(uv_loop_t *,int,uv_buf_t *,int64_t);
 void (*log_error)(RStream *,int);
 int no_buffers,eof;
} ReovimRStreamHost;
extern const ReovimRStreamHost reovim_rstream_host;
