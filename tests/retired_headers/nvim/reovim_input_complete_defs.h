#pragma once
#ifndef REOVIM_FWD_CURSOR_HOST
#define REOVIM_FWD_CURSOR_HOST
typedef struct ReovimCursorHost ReovimCursorHost;
extern const ReovimCursorHost reovim_cursor_host;
#endif
#include "nvim/reovim_lua_runtime_defs.h"
#include "nvim/reovim_userfunc_defs.h"
#ifndef REOVIM_FWD_EXTMARK_HOST
#define REOVIM_FWD_EXTMARK_HOST
typedef struct ReovimExtmarkHost ReovimExtmarkHost;
extern const ReovimExtmarkHost reovim_extmark_host;
#endif
#include "nvim/reovim_search_path_defs.h"
#include "nvim/reovim_storage_buffer_defs.h"
#include "nvim/reovim_input_defs.h"
#include "nvim/reovim_options_defs.h"
#include "nvim/reovim_value_defs.h"
#include "nvim/reovim_expression_defs.h"
#ifndef REOVIM_FWD_MEMLINE_HOST
#define REOVIM_FWD_MEMLINE_HOST
typedef struct ReovimMemlineHost ReovimMemlineHost;
extern const ReovimMemlineHost reovim_memline_host;
#endif
#include "nvim/reovim_mbyte_defs.h"
typedef struct ReovimPumHost ReovimPumHost;
extern const ReovimPumHost reovim_pum_host;
extern char reovim_dictionary_number_buffer[];
typedef struct {
 const int *mode;
 buf_T *const *current_buffer;
 const int *ignore_case;
 const void *buffers;
 size_t line_count_offset;
 int *wrap_scan;
} ReovimCompleteHost;
extern const ReovimCompleteHost reovim_complete_host;
bool reovim_compl_dir_forward(const ReovimCompleteHost *);
bool reovim_compl_shows_dir_backward(const ReovimCompleteHost *);
bool reovim_compl_shows_dir_forward(const ReovimCompleteHost *);
bool reovim_compl_status_adding(const ReovimCompleteHost *);
bool reovim_compl_status_sol(const ReovimCompleteHost *);
bool reovim_cot_fuzzy(const ReovimCompleteHost *);
bool reovim_ins_compl_active(const ReovimCompleteHost *);
bool reovim_ins_compl_cancel(const ReovimCompleteHost *);
bool reovim_ins_compl_enter_selects(const ReovimCompleteHost *);
bool reovim_ins_compl_has_shown_match(const ReovimCompleteHost *);
bool reovim_ins_compl_interrupted(const ReovimCompleteHost *);
bool reovim_ins_compl_is_match_selected(const ReovimCompleteHost *);
bool reovim_ins_compl_long_shown_match(const ReovimCompleteHost *);
bool reovim_ins_compl_preinsert_effect(const ReovimCompleteHost *);
bool reovim_ins_compl_preinsert_longest(const ReovimCompleteHost *);
bool reovim_ins_compl_used_match(const ReovimCompleteHost *);
bool reovim_is_nearest_active(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_cmdline(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_dictionary(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_eval(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_files(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_function(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_line_or_eval(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_none(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_normal(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_not_defined_yet(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_omni(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_path_defines(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_path_patterns(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_register(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_scroll(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_spell(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_tags(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_thesaurus(const ReovimCompleteHost *);
bool reovim_ctrl_x_mode_whole_line(const ReovimCompleteHost *);
void reovim_compl_status_clear(const ReovimCompleteHost *);
void reovim_ins_compl_enable_autocomplete(const ReovimCompleteHost *);
void reovim_ins_compl_init_get_longest(const ReovimCompleteHost *);
int reovim_get_compl_len(const ReovimCompleteHost *);
unsigned reovim_get_cot_flags(const ReovimCompleteHost *);
int reovim_ins_compl_col(const ReovimCompleteHost *);
int reovim_ins_compl_len(const ReovimCompleteHost *);
char * reovim_ins_compl_leader(const ReovimCompleteHost *);
size_t reovim_ins_compl_leader_len(const ReovimCompleteHost *);
void * reovim_cp_get_next(void *,const ReovimCompleteHost *);
void reovim_cp_set_next(void *,void *,const ReovimCompleteHost *);
void * reovim_cp_get_prev(void *,const ReovimCompleteHost *);
void reovim_cp_set_prev(void *,void *,const ReovimCompleteHost *);
bool reovim_ins_compl_pum_key(int,const ReovimCompleteHost *);
bool reovim_is_first_match(const void *,const ReovimCompleteHost *);
bool reovim_match_at_original_text(const void *,const ReovimCompleteHost *);
bool reovim_ins_compl_win_active(void *,const ReovimCompleteHost *);
void reovim_f_complete_add(typval_T *,typval_T *,const ReovimCompleteHost *);
void reovim_f_preinserted(typval_T *,const ReovimCompleteHost *);
bool reovim_thesaurus_func_complete(int,const ReovimCompleteHost *);
void reovim_free_insexpand_stuff(const ReovimCompleteHost *);
void reovim_save_orig_extmarks(const ReovimCompleteHost *);
void reovim_restore_orig_extmarks(const ReovimCompleteHost *);
void reovim_get_next_include_file_completion(int,const ReovimCompleteHost *);
