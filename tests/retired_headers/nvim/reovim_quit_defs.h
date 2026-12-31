#pragma once
#include "nvim/reovim_buffer_command_defs.h"
#include "nvim/event/defs.h"
typedef struct ReovimQuitHost {
 const ReovimExRangeHost *range;
 const ReovimExNavigationHost *navigation;
 const ReovimBufferCommandHost *buffers;
 const size_t *offsets;
 const int *ids;
 const bool *had_last;
 int *quit_more;
 const int *mapping_lock;
 const bool *interrupted;
 char *(*get_string)(VimVarIndex);
 bool (*current_locked)(void);
 void (*locked_message)(void);
 int (*confirm_more)(int);
 void (*suspend)(void);
 int (*cursor_valid)(win_T *);
 void (*cursor)(win_T *,bool);
 int (*peek)(void);
 Loop *loop;
 MultiQueue *const *events;
 bool (*empty)(MultiQueue *);
 void (*process)(MultiQueue *);
 bool (*poll)(Loop *,int64_t);
 uint64_t (*clock)(void);
} ReovimQuitHost;
extern const ReovimQuitHost reovim_quit_host;
extern int reovim_cmd_check_more(bool,bool,const ReovimQuitHost *);
extern bool reovim_cmd_before_quit(win_T *,bool,bool,const ReovimQuitHost *);
extern int reovim_cmd_before_quit_all(exarg_T *,const ReovimQuitHost *);
extern bool reovim_cmd_expression_locked(const ReovimQuitHost *);
extern void reovim_ex_stop(exarg_T *,const ReovimQuitHost *);
extern void reovim_cmd_sleep(int64_t,bool,const ReovimQuitHost *);
extern void reovim_ex_sleep(exarg_T *,const ReovimQuitHost *);
