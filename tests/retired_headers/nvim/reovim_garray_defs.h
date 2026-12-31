#pragma once
#include <stddef.h>
typedef struct ReovimArrayHost {
  void *(*alloc)(size_t);
  void *(*realloc)(void *, size_t);
  void (*free)(void *);
  void (*sort)(char **, int);
  int (*compare)(const char *, const char *);
  void (*warn)(int, size_t, size_t);
} ReovimArrayHost;
extern const ReovimArrayHost reovim_array_host;
