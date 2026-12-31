#pragma once
#include <stddef.h>
#include <stdbool.h>
#include "nvim/memory_defs.h"
typedef struct ReovimAllocationHost {
 void *(*malloc)(size_t);
 void *(*calloc)(size_t,size_t);
 void *(*realloc)(void *,size_t);
 void (*free)(void *);
 void (*release_scrollback)(bool);
 bool (*release_memfiles)(void);
 void (*exit)(const char *);
 void (*report)(size_t);
 const char *out_of_memory, *too_large;
 bool *trying, *reported;
 int *silent;
 struct consumed_blk **reuse;
 size_t *reused, *allocated;
} ReovimAllocationHost;
extern const ReovimAllocationHost reovim_allocation_host;
