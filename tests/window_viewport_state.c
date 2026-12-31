// Observe and seed Native window state without duplicating its layout in Lua.
int fixture_snapshot(win_T *w, int64_t *out)
{
 const int64_t data[]={w->w_cursor.lnum,w->w_cursor.col,w->w_cursor.coladd,
  w->w_valid,w->w_valid_cursor.lnum,w->w_valid_cursor.col,w->w_valid_cursor.coladd,
  w->w_valid_leftcol,w->w_valid_skipcol,w->w_viewport_invalid,w->w_lines_valid,
  w->w_topline,w->w_botline,w->w_topfill,w->w_skipcol,w->w_leftcol,w->w_topline_was_set,
  w->w_virtcol,w->w_wrow,w->w_wcol,w->w_curswant,w->w_set_curswant,
  w->w_cline_row,w->w_cline_height,w->w_cline_folded,w->w_empty_rows,w->w_filler_rows,
  w->w_redr_type,w->w_redraw_top,w->w_redraw_bot,w->w_view_height,w->w_view_width};
 memcpy(out,data,sizeof(data));return sizeof(data)/sizeof(*data);
}
void fixture_seed(win_T *w,int kind,int value)
{
 if(kind==0){w->w_valid=value;w->w_valid_cursor=w->w_cursor;w->w_valid_leftcol=w->w_leftcol;w->w_valid_skipcol=w->w_skipcol;w->w_redr_type=0;w->w_redraw_top=0;w->w_redraw_bot=0;w->w_viewport_invalid=false;}
 if(kind==1)w->w_skipcol=value;
 if(kind==2)w->w_topfill=value;
 if(kind==3)w->w_valid_cursor.lnum=value;
 if(kind==4)w->w_valid_cursor.col=value;
 if(kind==5)w->w_set_curswant=value;
 if(kind==6)w->w_lines_valid=0;
 if(kind==7){if(w->w_lines==NULL)w->w_lines=calloc((size_t)MAX(4,w->w_view_height),sizeof(*w->w_lines));int count=MIN(4,w->w_view_height);w->w_lines_valid=count;for(int i=0;i<count;i++){w->w_lines[i]=(wline_T){.wl_lnum=i+1,.wl_size=i+1,.wl_valid=true,.wl_folded=false,.wl_lastlnum=i+1};}}
 if(kind==8)w->w_leftcol=value;
}
void fixture_log(void){fixture_log_frame_layout(curtab->tp_topframe);}
int fixture_compare_int(int a,int b){return fixture_int_cmp(&a,&b);}
int fixture_all_windows(int *out)
{
 int n=0;FOR_ALL_TAB_WINDOWS(tp,w){out[n++]=w->handle;out[n++]=w->w_valid;out[n++]=w->w_lines_valid;out[n++]=w->w_redr_type;}return n;
}
