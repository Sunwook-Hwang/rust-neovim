#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
typedef struct ReovimKeyHost {
 const void *modifiers;
 const uint8_t *modifier_keys;
 const void *names;
 size_t names_len;
 const void *mice;
 const void *xkeys;
 size_t xkeys_len;
 const int *keys;
 char *output;
 int (*hash)(const char *,size_t);
 bool (*print)(int);
 const char *(*transchar)(int);
 bool (*compose)(const char *,const char *,int *);
 void *(*malloc)(size_t);
 void *(*realloc)(void *,size_t);
 char *(*variable)(const char *);
 const int *sid;
 void (*message)(const char *);
} ReovimKeyHost;
extern const ReovimKeyHost reovim_key_host;
