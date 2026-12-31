#pragma once
#include "nvim/buffer_defs.h"
#include "nvim/reovim_window_defs.h"
#include "nvim/reovim_allocation_defs.h"
#ifndef REOVIM_FWD_MEMLINE_HOST
#define REOVIM_FWD_MEMLINE_HOST
typedef struct ReovimMemlineHost ReovimMemlineHost;
extern const ReovimMemlineHost reovim_memline_host;
#endif
typedef struct {
 const ReovimWindowHost *window;
 const ReovimMemlineHost *memline;
 const ReovimAllocationHost *allocation;
 const int *top_number,*free_count;
 size_t changedtick,channel;
 int force;
} ReovimStorageBufferHost;
extern const ReovimStorageBufferHost reovim_storage_buffer_host;
bool reovim_buffer_type(const buf_T *,int,const ReovimStorageBufferHost *);
void reovim_buffer_reference(bufref_T *,buf_T *,const ReovimStorageBufferHost *);
void reovim_buffer_increment_tick(buf_T *,const ReovimStorageBufferHost *);
void reovim_storage_buffer_init_tick(buf_T *,const ReovimStorageBufferHost *);
bool reovim_buffer_empty(buf_T *,const ReovimStorageBufferHost *);
void reovim_buffer_alt_position(win_T *,const ReovimStorageBufferHost *);
linenr_T reovim_buffer_find_line(buf_T *,const ReovimStorageBufferHost *);
int reovim_buffer_dispatch(int,int,int,int,int,const ReovimStorageBufferHost *);
void reovim_buffer_free_titles(const ReovimStorageBufferHost *);
int reovim_buffer_highest_number(const ReovimStorageBufferHost *);
void reovim_buffer_current_no_write(const ReovimStorageBufferHost *);
void reovim_buffer_no_write(const buf_T *,bool,const ReovimStorageBufferHost *);
bool reovim_buffer_otherfile(char *,const ReovimStorageBufferHost *);
void reovim_buffer_reset_title(const ReovimStorageBufferHost *);
