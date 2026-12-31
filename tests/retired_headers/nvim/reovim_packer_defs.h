#pragma once
#include "nvim/reovim_allocation_defs.h"
typedef struct {
 const ReovimAllocationHost *allocation;
 void (*free_luaref)(int);
} ReovimPackerHost;
extern const ReovimPackerHost reovim_packer_host;
