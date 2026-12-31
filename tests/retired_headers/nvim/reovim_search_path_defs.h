#pragma once
#include "nvim/reovim_search_defs.h"
typedef struct {
 const ReovimSearchHost * search;
 size_t buf_fname;
 size_t buf_ffname;
 size_t buf_include;
 size_t buf_define;
 size_t buf_number;
 size_t win_set_curswant;
 char ** include_option;
 char ** define_option;
 const int * joinspaces;
 const int * tag_preview;
 char * io_buffer;
 size_t io_size;
 size_t line_size;
 char * (*copy_line)(int,char *);
 char * (*resolve_name)(char *,size_t,bool,char *);
 bool    (*equal_file)(char *,char *);
 void * (*open_file)(char *);
 void    (*ui)(int,char *);
 bool    (*word_char)(int);
 bool    (*word_ptr)(const char *);
 int    (*leader_length)(char *);
 char * (*word_start)(char *);
 char * (*word_end)(char *);
 int    (*add_completion)(char *,int,int,char *,int,bool);
 void    (*check_keys)(void);
 bool    (*interrupted)(void);
 void    (*prepare_window)(int);
 
 
 bool    (*get_file)(int,char *,int,bool);
 
} ReovimSearchPathHost;
extern const ReovimSearchPathHost reovim_search_path_host;
void reovim_find_pattern_in_path(char *,int,size_t,bool,bool,int,int,int,int,int,bool,bool,const ReovimSearchPathHost *);
