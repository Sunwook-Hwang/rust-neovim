#pragma once
#include <stddef.h>
#include <stdint.h>
typedef struct {
 uint8_t _unused;
} ReovimHashHost;
extern const ReovimHashHost reovim_hash_host;

struct hashitem_S;
void reovim_hash_debug_results(const ReovimHashHost *);
const char *reovim_hash_key_removed(const ReovimHashHost *);
