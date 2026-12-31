#pragma once
#include "nvim/reovim_options_defs.h"
typedef struct ReovimOptionStringHost {
const ReovimOptionHost * base;
const char ** fileformats;
const char ** hidden_values;

const char ** slash_values;
char ** slash_global;
char * short_flags;
char * (*encoding_getter)(void *,int);
char * (*highlight_getter)(void *,int);
char * (*event_getter)(void *,int);
void * event_global;
} ReovimOptionStringHost;
extern const ReovimOptionStringHost reovim_option_string_host;
