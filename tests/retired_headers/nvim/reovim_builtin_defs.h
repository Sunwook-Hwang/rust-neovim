#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
typedef struct ReovimValueControlHost ReovimValueControlHost;
extern const ReovimValueControlHost reovim_value_control_host;
#include "nvim/api/private/defs.h"
#include "nvim/pos_defs.h"
typedef struct ReovimBuiltinHost {
 const ReovimValueHost *values; const ReovimValueControlHost *control; const char *invalid_argument;
 const int *typebuf_length;const bool *autocmd_busy;const int *message_scrolled;int search_keep;
 bool windows;
 buf_T **current_buffer;size_t buffer_number,buffer_sequence,buffer_filetype;const int *getchar_busy,*wild_menu,*state;int command_mode;
 win_T **current_window;
 size_t buffer_offsets[6],window_offsets[5],wininfo_offsets[2],mark_offsets[4],mark_sizes[2];int *emsg_off,*ignored;size_t block_offsets[4];
} ReovimBuiltinHost;
extern const ReovimBuiltinHost reovim_builtin_host;
extern void reovim_builtin_serverstart(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_serverstop(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_state(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_getcharsearch(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_searchdecl(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_taglist(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_mode(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_debugbreak(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_changenr(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_did_filetype(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_eventhandler(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_foreground(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_getfontname(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_pumvisible(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_wildmenumode(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_wordcount(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_pum_getpos(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_swapfilelist(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_swapinfo(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_init_srand(const ReovimBuiltinHost *,uint32_t *);
extern void reovim_builtin_state_char(const ReovimBuiltinHost *,garray_T *,const char *,uint8_t);
extern void reovim_builtin_getmarklist(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_getjumplist(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_getchangelist(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern void reovim_builtin_swapname(const ReovimBuiltinHost *,typval_T *,typval_T *);
extern String reovim_builtin_block_string(const ReovimBuiltinHost *,const void *);
extern void reovim_builtin_region_range(const ReovimBuiltinHost *,typval_T *,pos_T,pos_T);
