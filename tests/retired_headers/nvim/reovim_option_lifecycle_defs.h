#pragma once
#include "nvim/reovim_options_defs.h"
struct ReovimOptionLifecycleHost {
void * table;
const ReovimOptionHost * base;
const unsigned * backup_flags;
const unsigned * virtual_flags;
const OptInt * side_scroll;
int * language_remap;
int * language_no_remap;

int command_height_index;
int * title;
int * icon;
OptInt * command_height;
};
typedef struct ReovimOptionLifecycleHost ReovimOptionLifecycleHost;
extern const ReovimOptionLifecycleHost reovim_option_lifecycle_host;
