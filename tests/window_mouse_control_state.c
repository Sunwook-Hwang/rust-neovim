// Native ownership initialization and command observers; controller bodies are production exports.
void fixture_prepare(void){FOR_ALL_TAB_WINDOWS(tp,w){win_grid_alloc(w);w->w_redr_type=UPD_VALID;}}
void fixture_scroll(int kind,int dir,int mods,int mode,int *out){
 int oldmods=mod_mask,oldstate=State;mod_mask=mods;State=mode;cmdarg_T cap={0};oparg_T op;clear_oparg(&op);cap.oap=&op;cap.arg=dir;cap.cmdchar=dir==MSCR_UP?K_MOUSEUP:dir==MSCR_DOWN?K_MOUSEDOWN:dir==MSCR_LEFT?K_MOUSELEFT:K_MOUSERIGHT;cap.count1=1;
 if(kind==0)do_mousescroll(&cap);else if(kind==1)nv_mousescroll(&cap);else ins_mousescroll(dir);
 out[0]=cap.count0;out[1]=cap.count1;out[2]=curwin->handle;out[3]=curbuf->handle;mod_mask=oldmods;State=oldstate;
}
void fixture_move_tab(int number){StlClickDefinition definition={.tabnr=number};StlClickDefinition *saved=tab_page_click_defs;int col=mouse_col;tab_page_click_defs=&definition;mouse_col=0;fixture_move_tab_to_mouse();mouse_col=col;tab_page_click_defs=saved;}
