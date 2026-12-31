# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Differential checks against unchanged OS input C production bodies."""
import sys
from pathlib import Path
import re
import subprocess

root = Path(__file__).resolve().parents[1]
out = root / 'build/abi/os-input'
out.mkdir(parents=True, exist_ok=True)
source = (root / 'upstream/neovim/src/nvim/os/input.c').read_text()
names = ['input_available', 'input_space', 'input_enqueue_raw', 'process_ctrl_c', 'push_event_key', 'check_multiclick']
masked = re.sub(r'/\*.*?\*/|//[^\n]*|"(?:\\.|[^"\\])*"', lambda m: ' ' * len(m[0]), source, flags=re.S)
bodies = []
for name in names:
    match = re.search(r'(?m)^(?:static )?(?:size_t|void|int|uint8_t) ' + name + r'\([^)]*\)\n\{', source)
    assert match, name
    brace = match.end() - 1
    depth, end = 1, brace + 1
    while depth:
        if masked[end] == '{': depth += 1
        elif masked[end] == '}': depth -= 1
        end += 1
    body = source[brace + 1:end - 1]
    assert '#ifdef REOVIM_RUST_CORE' in body
    body = body[body.index('#else') + len('#else'):body.rindex('#endif')]
    bodies.append(source[match.start():brace + 1] + body + '}')
bodies = '\n'.join(bodies)
for name in sorted(names, key=len, reverse=True):
    bodies = re.sub(r'\b' + name + r'\b', 'native_' + name, bodies)
prefix = r'''
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "nvim/keycodes.h"
#include "nvim/reovim_os_input_defs.h"
#define INPUT_BUFFER_SIZE ((0xfff * 4) + MAX_KEY_CODE_LEN)
#undef MIN
#define MIN(a,b) ((a)<(b)?(a):(b))
static char input_buffer[INPUT_BUFFER_SIZE];
static char *input_read_pos=input_buffer, *input_write_pos=input_buffer;
static bool ctrl_c_interrupts=true,got_int=false;
static int64_t p_mouset=500;
static uint64_t current_time;
static uint64_t os_hrtime(void) { return current_time; }
uint64_t uv_hrtime(void) { return current_time; }
static void unused(void) { abort(); }
extern void reovim_input_enqueue_raw(const char *,size_t,const ReovimOsInputHost *);
extern void reovim_process_ctrl_c(const ReovimOsInputHost *);
extern int reovim_push_event_key(uint8_t *,int,const ReovimOsInputHost *);
extern uint8_t reovim_check_multiclick(int,int,int,int,bool *,const ReovimOsInputHost *);
'''
# Keep all function-pointer fields valid even when a tested function does not use them.
initialize = []
for typ, obj, header in [('ReovimOsInputHost','host','reovim_os_input_defs.h'),
                        ('ReovimStateHost','state','reovim_input_state_defs.h'),
                        ('ReovimInputBufferHost','buffers','reovim_input_buffer_defs.h')]:
    source = ((root / 'tests/retired_headers/nvim' / header) if (root / 'tests/retired_headers/nvim' / header).exists() else (root / 'upstream/neovim/src/nvim' / header)).read_text()
    for field in re.findall(r'\(\*(\w+)\)\(', source):
        initialize.append(f'{obj}.{field}=(__typeof__({obj}.{field}))unused;')
program = prefix + bodies + r'''
static uint32_t random_state=9273;
static uint32_t next_random(void) { random_state^=random_state<<13;random_state^=random_state>>17;random_state^=random_state<<5;return random_state; }
int main(void) {
 ReovimOsInputHost host={0};ReovimStateHost state={0};ReovimInputBufferHost buffers={0};
''' + '\n'.join(initialize) + r'''
 char rust_buffer[INPUT_BUFFER_SIZE],source[INPUT_BUFFER_SIZE];
 char *read=rust_buffer,*write=rust_buffer;
 bool interrupt=true,interrupted=false;int event_index=0;
 ReovimMouseClicks clicks={0};
 host.buffers=&buffers;host.state=&state;host.buffer=rust_buffer;host.capacity=INPUT_BUFFER_SIZE;
 host.read=&read;host.write=&write;host.interrupt_control_c=&interrupt;state.interrupted=&interrupted;
 buffers.modifier_flags[2]=MOD_MASK_CTRL;
 host.event_index=&event_index;host.event_key[0]=K_SPECIAL;host.event_key[1]=KS_EXTRA;host.event_key[2]=KE_EVENT;
 host.key_bytes[0]=K_SPECIAL;host.key_bytes[1]=KS_MODIFIER;
 host.mouse_state=&clicks;host.mouse_time=&p_mouset;
 int ranges[3][2]={{KE_LEFTMOUSE,KE_RIGHTRELEASE},{KE_X1MOUSE,KE_X2RELEASE},{KE_MOUSEDOWN,KE_MOUSERIGHT}};
 memcpy(host.mouse_ranges,ranges,sizeof(ranges));host.mouse_move=KE_MOUSEMOVE;
 int codes[5]={KE_LEFTMOUSE,KE_RIGHTMOUSE,KE_MIDDLEMOUSE,KE_X1MOUSE,KE_X2MOUSE};memcpy(host.mouse_clicks,codes,sizeof(codes));
 uint8_t mods[3]={MOD_MASK_2CLICK,MOD_MASK_3CLICK,MOD_MASK_4CLICK};memcpy(host.click_modifiers,mods,sizeof(mods));
 size_t cases=0;
 for(int round=0;round<4000;round++) {
  size_t start=next_random()%INPUT_BUFFER_SIZE, length=next_random()%(INPUT_BUFFER_SIZE-start+1);
  size_t incoming=next_random()%INPUT_BUFFER_SIZE;
  for(size_t i=0;i<INPUT_BUFFER_SIZE;i++) input_buffer[i]=rust_buffer[i]=(char)next_random(),source[i]=(char)next_random();
  input_read_pos=input_buffer+start;input_write_pos=input_read_pos+length;read=rust_buffer+start;write=read+length;
  native_input_enqueue_raw(source,incoming);reovim_input_enqueue_raw(source,incoming,&host);
  assert(input_read_pos-input_buffer==read-rust_buffer);assert(input_write_pos-input_buffer==write-rust_buffer);
  assert(memcmp(input_buffer,rust_buffer,INPUT_BUFFER_SIZE)==0);cases++;
  ctrl_c_interrupts=interrupt=(next_random()%4)!=0;got_int=interrupted=(next_random()%4)==0;
  native_process_ctrl_c();reovim_process_ctrl_c(&host);
  assert(got_int==interrupted);assert(input_read_pos-input_buffer==read-rust_buffer);
  assert(memcmp(input_buffer,rust_buffer,INPUT_BUFFER_SIZE)==0);cases++;
 }
 for(int round=0;round<1000;round++) {
  uint8_t a[8]={0},b[8]={0};int maximum=(int)(next_random()%6);
  int size=native_push_event_key(a,maximum),actual=reovim_push_event_key(b,maximum,&host);
  assert(size==actual);assert(memcmp(a,b,sizeof(a))==0);cases++;
 }
 int events[]={KE_LEFTMOUSE,KE_RIGHTMOUSE,KE_MIDDLEMOUSE,KE_X1MOUSE,KE_X2MOUSE,KE_LEFTDRAG,KE_LEFTRELEASE,KE_MOUSEMOVE,KE_MOUSEDOWN};
 for(int round=0;round<5000;round++) {
  current_time += (next_random()%8)*100000000;
  int code=events[next_random()%(sizeof(events)/sizeof(events[0]))];int grid=next_random()%2,row=next_random()%2,column=next_random()%2;
  bool skip=false,actual_skip=false;
  uint8_t expected=native_check_multiclick(code,grid,row,column,&skip),actual=reovim_check_multiclick(code,grid,row,column,&actual_skip,&host);
  assert(expected==actual && skip==actual_skip);cases++;
 }
 printf("%zu original C/Rust OS input cases passed\n",cases);return 0;
}
'''
(out / 'probe.c').write_text(program)
subprocess.run(['cargo','build','--release','--offline','--locked'],cwd=root,check=True)
subprocess.run(['cc','-std=gnu11','-O1','-g','-fsanitize=address,undefined',
 '-I/opt/homebrew/include','-I/opt/homebrew/include/luajit-2.1','-I'+str(root/'build/reovim/src/nvim/auto'),
 '-I'+str(root/'upstream/neovim/src'), '-I' + str(root / 'tests/retired_headers'),'-I'+str(root/'build/reovim/include'),
 '-I'+str(root/'build/reovim/cmake.config'),str(out/'probe.c'),
 str(root/'target/release/libreovim_core.a'), *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),'-o',str(out/'probe')],check=True)
subprocess.run([str(out/'probe')],check=True)
