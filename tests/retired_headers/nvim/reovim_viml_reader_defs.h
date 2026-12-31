#pragma once
#include "nvim/viml/parser/parser_defs.h"
typedef struct ReovimMbyteHost ReovimMbyteHost;
extern const ReovimMbyteHost reovim_mbyte_host;
typedef struct ReovimVimlReaderHost {
 const ReovimMbyteHost *mbyte;
 void *(*malloc)(size_t),*(*realloc)(void *,size_t);
 void (*free)(void *);
 void (*check)(bool);
} ReovimVimlReaderHost;
extern const ReovimVimlReaderHost reovim_viml_reader_host;
extern void reovim_viml_simple_line(void *,ParserLine *);
extern void reovim_viml_reader_line(ParserInputReader *,ParserLine *,const ReovimVimlReaderHost *);
extern bool reovim_viml_remaining_line(ParserState *,ParserLine *,const ReovimVimlReaderHost *);
extern void reovim_viml_destroy(ParserState *,const ReovimVimlReaderHost *);
extern void reovim_viml_init(ParserState *,ParserLineGetter,void *,ParserHighlight *);
extern void reovim_viml_advance(ParserState *,size_t,const ReovimVimlReaderHost *);
extern void reovim_viml_highlight(ParserState *,ParserPosition,size_t,const char *,const ReovimVimlReaderHost *);
