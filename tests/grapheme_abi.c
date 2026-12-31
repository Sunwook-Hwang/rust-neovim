#include <sys/mman.h>
#include <unistd.h>
static size_t checks;
static void compare(const char *p, int size, bool bounded)
{
  trace_base = p; trace_hash = trace_calls = 0;
  int c = bounded ? utfc_ptr2len_len(p, size) : utfc_ptr2len(p);
  uint64_t c_hash = trace_hash, c_calls = trace_calls;
  trace_hash = trace_calls = 0;
  int rust = bounded ? reovim_utfc_ptr2len_len(p, size, utf_composinglike)
                     : reovim_utfc_ptr2len(p, utf_composinglike);
  if (c != rust || c_hash != trace_hash || c_calls != trace_calls) {
    fprintf(stderr, "Cluster mismatch: case=%zu, size=%d, C=%d, Rust=%d\n", checks, size, c, rust);
    exit(1);
  }
  checks++;
  int direct = reovim_cluster_len(p,size,bounded,utf8proc_grapheme_break_stateful,p_arshape && !p_tbidi);
  if(c != direct) {
    fprintf(stderr,"Direct cluster mismatch: case=%zu size=%d C=%d Rust=%d\n",checks,size,c,direct);
    exit(1);
  }
  checks++;
}
static void check_string(const char *p, size_t len)
{
  compare(p, 0, false);
  compare(p, -1, true);
  for (size_t n = 0; n <= len; n++) {
    // Exact allocations let ASan catch accidental reads after a size bound.
    char *copy = malloc(n ? n : 1);
    if (n) memcpy(copy, p, n);
    compare(copy, (int)n, true);
    free(copy);
  }
}
int main(void)
{
  const char *cases[] = {"", "ASCII", "한글", "한", "é", "á̈̂", "🙂", "👨‍👩‍👧‍👦", "🇰🇷🇺🇸",
                         "👍🏽", "❤️", "لا", "لأ", "لآ", "لإ", "\r\n", "\xfc\x80\x80\x80\x80\x80"};
  for (int shape = 0; shape < 2; shape++) for (int bidi = 0; bidi < 2; bidi++) {
    p_arshape = shape; p_tbidi = bidi;
    for (int code=-4;code<=0x10ffff;code++) {
      bool arabic=p_arshape && !p_tbidi;
      if(arabic_maycombine(code)!=reovim_arabic_maycombine(code,arabic)
         || arabic_combine(0x0644,code)!=reovim_arabic_combine(0x0644,code,arabic)
         || reovim_arabic_combine(-1,code,arabic)) return 1;
      int32_t a=0,b=0;
      int previous=code % 2 ? 0x0644 : 0x1f1f0;
      if(utf_iscomposing(previous,code,&a)!=reovim_iscomposing(previous,code,&b,
           utf8proc_grapheme_break_stateful,arabic) || a!=b) return 1;
      checks+=4;
    }
    for(size_t i=0;i<sizeof(cases)/sizeof(cases[0]);i++) {
      const char *text=cases[i];
      for(size_t offset=0;offset<=strlen(text);offset++) {
        int32_t a=0,b=0;
        if(real_composinglike(text,text+offset,&a)!=reovim_composinglike(text,text+offset,&b,
             utf8proc_grapheme_break_stateful,p_arshape && !p_tbidi) || a!=b) return 1;
        checks++;
      }
    }
    for (size_t i = 0; i < sizeof(cases)/sizeof(cases[0]); i++) check_string(cases[i], strlen(cases[i]) + 1);
  }
  p_arshape = true; p_tbidi = false;
  // All lead/second byte pairs, including overlong sequences, invalid leads,
  // NUL, continuation bytes and legacy 5/6-byte lengths.
  for (unsigned lead = 0; lead <= 255; lead++) for (unsigned next = 0; next <= 255; next++) {
    char p[10] = {(char)lead, (char)next, (char)0x80, (char)0x80, (char)0x80, (char)0x80, 'a', (char)0xcc, (char)0x81, 0};
    check_string(p, sizeof(p));
  }
  uint32_t random = 123456789;
  for (size_t trial = 0; trial < 50000; trial++) {
    char p[34];
    for (size_t i = 0; i < sizeof(p)-1; i++) { random = random * 1664525u + 1013904223u; p[i] = (char)(random >> 24); }
    p[33] = 0;
    check_string(p, sizeof(p));
  }
  // Guard pages also trap Rust reads, which are not ASan-instrumented here.
  size_t page = (size_t)sysconf(_SC_PAGESIZE);
  char *guard = mmap(NULL, 2 * page, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0);
  if (guard == MAP_FAILED || mprotect(guard + page, page, PROT_NONE)) return 1;
  for (size_t i = 0; i < sizeof(cases)/sizeof(cases[0]); i++) {
    size_t len = strlen(cases[i]) + 1;
    for (size_t size = 0; size <= len; size++) {
      char *p = guard + page - size;
      if (size) memcpy(p, cases[i], size);
      compare(p, (int)size, true);
    }
    char *p = guard + page - len;
    memcpy(p, cases[i], len);
    compare(p, 0, false);
  }
  munmap(guard, 2 * page);
  compare(NULL, 0, true); compare(NULL, -1, true);
  printf("%zu C/Rust cluster comparisons passed, including callback order/state and exact size bounds\n", checks);
  return 0;
}
