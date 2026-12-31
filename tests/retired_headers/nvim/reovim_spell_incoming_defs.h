#pragma once
#include "nvim/spell.h"
char *reovim_spell_language_parse_direct(win_T *);
size_t reovim_spell_lookup_check_direct(win_T *,char *,hlf_T *,int *,bool);
size_t reovim_spell_navigation_move_direct(win_T *,int,smt_T,bool,hlf_T *);
char *reovim_spell_word_end_direct(char *,win_T *);
int reovim_spell_word_start_direct(int);
void reovim_spell_expand_cap_direct(colnr_T);
size_t reovim_spell_previous_direct(win_T *);
void reovim_spell_dump_direct(char *,int,Direction *,int);
void reovim_spell_repall_direct(exarg_T *);
void reovim_spell_info_direct(exarg_T *);
void reovim_spell_ex_dump_direct(exarg_T *);
const char *reovim_spell_option_language_direct(void *);
const char *reovim_spell_option_direct(void);
const char *reovim_spell_compile_cap_direct(void *);
void reovim_spell_reload_direct(void);
bool reovim_spell_window_direct(win_T *);
void reovim_spell_table_init_direct(void);
bool reovim_spell_need_cap_direct(win_T *,linenr_T,colnr_T);
void reovim_spell_cat_line_direct(char *,char *,int);
int reovim_spell_expand_direct(linenr_T,char *,char ***);
char *reovim_spell_soundfold_direct(const char *);
bool reovim_spell_valid_file_direct(const char *);
bool reovim_spell_valid_language_direct(const char *);
slang_T *reovim_spell_file_load_direct(char *,char *,slang_T *,bool);
