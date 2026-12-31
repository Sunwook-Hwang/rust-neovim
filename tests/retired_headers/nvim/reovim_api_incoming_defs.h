#pragma once
#include "nvim/api/private/helpers.h"
#include "nvim/api/ui.h"
#include "nvim/api/vim.h"
#include "nvim/api/vimscript.h"
#include "nvim/api/extmark.h"
#include "nvim/api/buffer.h"
extern __typeof__(api_clear_error) reovim_api_direct_api_clear_error;
extern __typeof__(api_free_array) reovim_api_direct_api_free_array;
extern __typeof__(api_free_dict) reovim_api_direct_api_free_dict;
extern __typeof__(api_free_object) reovim_api_direct_api_free_object;
extern __typeof__(api_free_string) reovim_api_direct_api_free_string;
extern __typeof__(api_metadata) reovim_api_direct_api_metadata;
extern __typeof__(api_set_sctx) reovim_api_direct_api_set_sctx;
extern __typeof__(arena_array) reovim_api_direct_arena_array;
extern __typeof__(arena_dict) reovim_api_direct_arena_dict;
extern __typeof__(copy_array) reovim_api_direct_copy_array;
extern __typeof__(dict_check_writable) reovim_api_direct_dict_check_writable;
extern __typeof__(ns_initialized) reovim_api_direct_ns_initialized;
extern __typeof__(nvim_buf_set_lines) reovim_api_direct_nvim_buf_set_lines;
extern __typeof__(nvim_create_buf) reovim_api_direct_nvim_create_buf;
extern __typeof__(remote_ui_disconnect) reovim_api_direct_remote_ui_disconnect;
extern __typeof__(remote_ui_event) reovim_api_direct_remote_ui_event;
extern __typeof__(remote_ui_flush_pending_data) reovim_api_direct_remote_ui_flush_pending_data;

extern __typeof__(remote_ui_connect) reovim_api_direct_remote_ui_connect;
extern __typeof__(nvim__chan_set_detach) reovim_api_direct_nvim__chan_set_detach;
extern __typeof__(nvim_command) reovim_api_direct_nvim_command;
