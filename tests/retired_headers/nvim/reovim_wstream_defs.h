#pragma once
#include "nvim/reovim_stream_defs.h"
typedef struct {int error;intptr_t result;} ReovimFileWriteResult;
typedef struct {
 const ReovimStreamHost *stream;
 size_t request_size,request_stream,request_buffer,request_uv,request_data;
 int (*write)(uv_write_t *,uv_stream_t *,void *,size_t,uv_write_cb);
 ReovimFileWriteResult (*file_write)(uv_loop_t *,int,void *,size_t,int64_t);
 int no_memory,unknown;
} ReovimWStreamHost;
extern const ReovimWStreamHost reovim_wstream_host;
