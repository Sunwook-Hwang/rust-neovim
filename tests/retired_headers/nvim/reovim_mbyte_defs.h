#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "nvim/reovim_value_defs.h"
typedef struct ReovimMbyteHost {
 const struct ReovimViewportHost *viewport;
 const unsigned *cmp_flags;
 bool (*compose)(const char *,const char *,int *);
 int (*boundclass)(int);
 const int *arabic;
 const int *bidi;
 char *io;
 size_t io_size;
 const uint8_t *utf8_lengths_zero;
 bool (*iscomposing)(int);
 const void *current_buf;
 char **internal_encoding;
} ReovimMbyteHost;
extern const ReovimMbyteHost reovim_mbyte_host;
