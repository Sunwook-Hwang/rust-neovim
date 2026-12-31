
#include <sys/mman.h>
#include <unistd.h>
static size_t checks;
static void check(const char *name, const char *p, int c, int rust)
{
  if (c != rust) {
    fprintf(stderr, "%s mismatch: case=%zu, lead=%02x, C=%d, Rust=%d\n",
            name, checks, (unsigned char)p[0], c, rust);
    exit(1);
  }
  checks++;
}
static void compare_info(const char *p, unsigned len)
{
  check("char_info", p, utf_ptr2CharInfo_impl((const uint8_t *)p, len),
        reovim_utf_ptr2char_info((const uint8_t *)p, len));
}
static void compare_bounded(const char *p, int size)
{
  check("bounded_length", p, utf_ptr2len_len(p, size), reovim_utf_ptr2len_len(p, size));
}
static void compare(const char *p)
{
  check("decode", p, utf_ptr2char(p), reovim_utf_ptr2char(p));
  check("length", p, utf_ptr2len(p), reovim_utf_ptr2len(p));
  compare_bounded(p, 7);
  if ((unsigned char)p[0] >= 0x80) compare_info(p, utf8len_tab[(unsigned char)p[0]]);
}
static void encode(uint32_t c, unsigned len, char *p)
{
  static const unsigned char leads[] = {0, 0, 0xc0, 0xe0, 0xf0, 0xf8, 0xfc};
  for (unsigned i = len - 1; i > 0; i--) {
    p[i] = (char)(0x80 | (c & 0x3f));
    c >>= 6;
  }
  p[0] = (char)(leads[len] | c);
  p[len] = 0;
}
int main(void)
{
  // Include surrogates, overlong encodings and legacy 5/6-byte sequences:
  // Neovim's byte decoder deliberately does not validate Unicode scalars.
  for (uint32_t c = 0; c <= 0x10ffff; c++) {
    char p[7];
    unsigned len = c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4;
    if (len == 1) { p[0] = (char)c; p[1] = 0; } else { encode(c, len, p); }
    compare(p);
    encode(c, 6, p);
    compare(p);
  }
  for (unsigned lead = 0; lead < 256; lead++) for (unsigned next = 0; next < 256; next++) {
    char p[7] = {(char)lead, (char)next, (char)0x80, (char)0x80, (char)0x80, (char)0x80, 0};
    compare(p);
  }
  uint32_t random = 123456789;
  for (size_t trial = 0; trial < 1000000; trial++) {
    char p[7];
    for (size_t i = 0; i < 6; i++) { random = random * 1664525u + 1013904223u; p[i] = (char)(random >> 24); }
    p[6] = 0;
    compare(p);
    // Supplied lengths are part of the CharInfo ABI, including 0/1 and
    // lengths differing from the lead. Keep its exact negative results.
    if (trial < 10000) for (unsigned len = 0; len <= 6; len++) compare_info(p, len);
  }
  // Unlike the C driver's ASan, protected pages also trap Rust overreads.
  size_t page = (size_t)sysconf(_SC_PAGESIZE);
  char *guard = mmap(NULL, 2 * page, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0);
  if (guard == MAP_FAILED || mprotect(guard + page, page, PROT_NONE)) return 1;
  for (unsigned len = 2; len <= 6; len++) {
    const uint32_t values[] = {0, 0x7f, 0x7ff, 0xffff, 0x1fffff, 0x3ffffff, 0x7fffffff};
    for (size_t i = 0; i < sizeof(values)/sizeof(values[0]); i++) {
      unsigned bits = len == 6 ? 31 : 5 * len + 1;
      char encoded[7];
      encode(values[i] & ((1u << bits) - 1), len, encoded);
      for (unsigned n = 0; n <= len; n++) {
        char *p = guard + page - n - 1;
        memcpy(p, encoded, n); p[n] = 0;
        compare(p);
        compare_bounded(p, -1); compare_bounded(p, 0);
        for (unsigned size = 1; size <= n + 1; size++) compare_bounded(p, (int)size);
        if (n > 0) {
          p = guard + page - n;
          memcpy(p, encoded, n);
          // No NUL is available beyond this exact bounded allocation.
          compare_bounded(p, (int)n);
        }
      }
      for (unsigned n = 1; n < len; n++) for (unsigned invalid = 0; invalid < 256; invalid++) {
        if ((invalid & 0xc0) == 0x80) continue;
        char *p = guard + page - n - 1;
        memcpy(p, encoded, n); p[n] = (char)invalid;
        compare(p);
      }
    }
  }
  munmap(guard, 2 * page);
  printf("%zu C/Rust UTF-8 primitive comparisons passed, including supplied lengths and protected page boundaries\n", checks);
  return 0;
}
