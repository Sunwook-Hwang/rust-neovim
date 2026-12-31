#pragma once
#include "nvim/reovim_option_lifecycle_defs.h"
typedef struct ReovimOptionInitialHost {
 const ReovimOptionHost *base;
 char **shell;
 char **help_language;
 char **file_encoding;
 const char *separator;
 const char *temporary;
 const int *slash;
 char *separator_normal;
 char *separator_other;
 char *separator_string;
} ReovimOptionInitialHost;
extern const ReovimOptionInitialHost reovim_option_initial_host;
