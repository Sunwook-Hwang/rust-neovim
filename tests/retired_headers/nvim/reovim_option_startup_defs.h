#pragma once
#include "nvim/reovim_option_initial_defs.h"
typedef struct ReovimOptionStartupHost {
 const ReovimOptionInitialHost *initial;
 const int *indices;
 const size_t *buffer_sentinels;
 OptInt *window_value;
 
 char ***clear_strings;
} ReovimOptionStartupHost;
extern const ReovimOptionStartupHost reovim_option_startup_host;
