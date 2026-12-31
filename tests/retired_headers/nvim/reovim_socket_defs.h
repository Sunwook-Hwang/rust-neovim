#pragma once
#include "nvim/reovim_stream_defs.h"
typedef struct {
 const ReovimStreamHost *base;
 Loop *main_loop;
 size_t address;
 size_t address_size;
 size_t uv;
 size_t addrinfo;
 size_t stream;
 size_t data;
 size_t callback;
 size_t close_callback;
 size_t events;
 size_t handle_type;
 size_t ai_next;
 size_t ai_address;
 size_t request_data;
 size_t request_handle;
 size_t read_size;
 int (*lookup)(uv_loop_t *,const char *,const char *,bool,struct addrinfo **);
 uint16_t (*get_port)(uv_tcp_t *);
 bool (*digits)(char **,intmax_t *);
 const char *(*translate)(const char *);
 void (*log)(int,const char *,int);
 bool (*alive_scratch)(Loop *,const char *);
 int tcp_type;
 int invalid;
 int access;
 int in_use;
 int no_entry;
 int no_truncate;
} ReovimSocketHost;
extern const ReovimSocketHost reovim_socket_host;
