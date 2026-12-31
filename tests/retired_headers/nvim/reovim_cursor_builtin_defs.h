#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimPositionHost ReovimPositionHost;
extern const ReovimPositionHost reovim_position_host;
typedef struct ReovimCursorBuiltinHost {
 const struct ReovimViewportHost *viewport;
 const ReovimEvaluatorHost *evaluator;
 const ReovimPositionHost *position;
 win_T *const *current;
 size_t offsets[5];
 int virtual_valid;
 buf_T *const *current_buffer;
 size_t buffer_number,window_diff;
 char *const *split_keep;
 bool *skip_top;
 tabpage_T *const *current_tab;
 win_T *const *first_window;
 size_t list_offsets[2];
 
 size_t visual_mode;
} ReovimCursorBuiltinHost;
extern const ReovimCursorBuiltinHost reovim_cursor_builtin_host;
extern void reovim_getpos_both(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv, bool getcurpos, bool charcol);
extern void reovim_set_position(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv, bool charpos);
extern void reovim_f_getcharpos(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_getcurpos(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_getcursorcharpos(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_getpos(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_setcharpos(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_setpos(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_set_cursorpos(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv, bool charcol);
extern void reovim_f_cursor(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_setcursorcharpos(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_get_col(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv, bool charcol);
extern win_T *reovim_get_optional_window(const ReovimCursorBuiltinHost *,typval_T *argvars, int idx);
extern void reovim_f_line(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_line2byte(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_byte2line(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_charcol(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_col(const ReovimCursorBuiltinHost *,typval_T *argvars, typval_T *rettv);
extern void reovim_f_nextnonblank(const ReovimCursorBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_prevnonblank(const ReovimCursorBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_gettagstack(const ReovimCursorBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_settagstack(const ReovimCursorBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_tabpagebuflist(const ReovimCursorBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_visualmode(const ReovimCursorBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_shiftwidth(const ReovimCursorBuiltinHost *,typval_T *,typval_T *);
