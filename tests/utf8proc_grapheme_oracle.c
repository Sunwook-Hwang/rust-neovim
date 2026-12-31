/* C utf8proc 2.11.3 oracle for the U2 grapheme-break port (tests/utf8proc_parity_verify.py).
 *
 * Writes a little-endian dump to argv[1]; the ignored Rust test
 * `utf8proc::grapheme_break::tests::c_oracle_dump_matches` replays every input and compares.
 *
 *   "U2G1"
 *   u32 nreps,   i32 reps[nreps]     one codepoint per (boundclass, indic_conjunct_break)
 *                                    class over 0..=0x10FFFF, plus out-of-range values
 *   u32 nstates, i32 states[nstates] 0, every bc + (icb << 8), a few out-of-domain bytes
 *   NULL state:  u8 brk          for a in reps, b in reps
 *   per state:   u8 brk, i32 st  for s in states, a in reps, b in reps
 *   per cp (0..=0x10FFFF, then 4 out-of-range):
 *                u8 bits (bit0 break(32,cp), bit1 break(cp,32), bit2 stateful(cp,cp) from 0),
 *                i32 st (state after bit2)
 *   u32 nseq; per seq: u32 len, i32 cps[len], then (u8 brk, i32 st)[len-1]
 *                (one continuous stateful walk starting from state 0)
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <utf8proc.h>

static FILE *out;

static void w8(uint8_t v) { fputc(v, out); }
static void w32(int32_t v) {
  uint32_t u = (uint32_t)v;
  uint8_t b[4] = {u & 0xff, (u >> 8) & 0xff, (u >> 16) & 0xff, u >> 24};
  fwrite(b, 1, 4, out);
}

static void seq(const int32_t *cps, uint32_t len) {
  w32((int32_t)len);
  for (uint32_t i = 0; i < len; i++) w32(cps[i]);
  int32_t st = 0;
  for (uint32_t i = 1; i < len; i++) {
    w8(utf8proc_grapheme_break_stateful(cps[i - 1], cps[i], &st));
    w32(st);
  }
}

#define SEQ(...)                                                  \
  do {                                                            \
    static const int32_t s_[] = {__VA_ARGS__};                    \
    seq(s_, sizeof(s_) / sizeof(s_[0]));                          \
  } while (0)

int main(int argc, char **argv) {
  if (argc != 2 || strcmp(utf8proc_version(), "2.11.3") != 0) {
    fprintf(stderr, "usage: oracle OUT (needs utf8proc 2.11.3, got %s)\n", utf8proc_version());
    return 2;
  }
  out = fopen(argv[1], "wb");
  if (!out) return 2;
  fwrite("U2G1", 1, 4, out);

  /* Representatives: first codepoint of every (boundclass, icb) class + out-of-range. */
  int32_t reps[512];
  uint32_t nreps = 0;
  static uint8_t seen[64][4];
  for (int32_t cp = 0; cp <= 0x10ffff; cp++) {
    const utf8proc_property_t *p = utf8proc_get_property(cp);
    if (!seen[p->boundclass][p->indic_conjunct_break]) {
      seen[p->boundclass][p->indic_conjunct_break] = 1;
      reps[nreps++] = cp;
    }
  }
  reps[nreps++] = -1;
  reps[nreps++] = 0x110000;
  w32((int32_t)nreps);
  for (uint32_t i = 0; i < nreps; i++) w32(reps[i]);

  int32_t states[128];
  uint32_t nstates = 0;
  states[nstates++] = 0;
  for (int32_t icb = 0; icb <= 3; icb++)
    for (int32_t bc = 0; bc <= UTF8PROC_BOUNDCLASS_E_ZWG; bc++)
      if (bc + (icb << 8) != 0) states[nstates++] = bc + (icb << 8);
  states[nstates++] = 0x15;  /* bound class byte past E_ZWG */
  states[nstates++] = 0x3f;
  states[nstates++] = 0xff;
  states[nstates++] = 0x115;
  states[nstates++] = 0x401; /* icb past CONSONANT */
  w32((int32_t)nstates);
  for (uint32_t i = 0; i < nstates; i++) w32(states[i]);

  for (uint32_t a = 0; a < nreps; a++)
    for (uint32_t b = 0; b < nreps; b++) w8(utf8proc_grapheme_break_stateful(reps[a], reps[b], NULL));
  for (uint32_t s = 0; s < nstates; s++)
    for (uint32_t a = 0; a < nreps; a++)
      for (uint32_t b = 0; b < nreps; b++) {
        int32_t st = states[s];
        w8(utf8proc_grapheme_break_stateful(reps[a], reps[b], &st));
        w32(st);
      }

  static const int32_t extras[] = {-1, -100, 0x110000, 0x7fffffff};
  for (int64_t i = 0; i < 0x110000 + 4; i++) {
    int32_t cp = i < 0x110000 ? (int32_t)i : extras[i - 0x110000];
    int32_t st = 0;
    uint8_t bits = (uint8_t)(utf8proc_grapheme_break(32, cp) |
                             (utf8proc_grapheme_break(cp, 32) << 1) |
                             (utf8proc_grapheme_break_stateful(cp, cp, &st) << 2));
    w8(bits);
    w32(st);
  }

  enum { NSEQ = 25 };
  w32(NSEQ);
  /* ZWJ emoji: family, rainbow flag, kiss, ZWJ before a non-pictographic. */
  SEQ(0x1F468, 0x200D, 0x1F469, 0x200D, 0x1F467, 0x200D, 0x1F466, 0x41);
  SEQ(0x1F3F3, 0xFE0F, 0x200D, 0x1F308, 0x1F3F3);
  SEQ(0x1F469, 0x200D, 0x2764, 0xFE0F, 0x200D, 0x1F48B, 0x200D, 0x1F468);
  SEQ(0x61, 0x200D, 0x1F600, 0x1F600, 0x200D, 0x61);
  SEQ(0x1F600, 0x0301, 0x0301, 0x200D, 0x1F600, 0x200D, 0x200D, 0x1F600);
  /* Regional indicators: even, odd, interrupted. */
  SEQ(0x1F1F0, 0x1F1F7, 0x1F1FA, 0x1F1F8, 0x1F1EF, 0x1F1F5);
  SEQ(0x1F1F0, 0x1F1F7, 0x1F1FA);
  SEQ(0x1F1F0, 0x41, 0x1F1F7, 0x1F1FA, 0x0301, 0x1F1F8);
  /* Hangul: L V T, LV T, LVT, L L V, T T, precomposed text. */
  SEQ(0x1100, 0x1161, 0x11A8, 0xAC00, 0x11A8, 0xAC01, 0x11A8, 0x1100, 0x1100, 0x1161, 0x11A8, 0x11A8);
  SEQ(0xD55C, 0xAD6D, 0xC5B4, 0x1161, 0x11A8, 0x1100, 0xAC00);
  /* Indic conjuncts (InCB): Devanagari KA VIRAMA SSA, ZWJ, double virama, nukta, Bengali. */
  SEQ(0x0915, 0x094D, 0x0937, 0x093F, 0x0915);
  SEQ(0x0915, 0x094D, 0x200D, 0x0937, 0x0020, 0x0915);
  SEQ(0x0915, 0x094D, 0x094D, 0x0937, 0x0915, 0x093C, 0x094D, 0x0937);
  SEQ(0x0995, 0x09CD, 0x09B7, 0x0995, 0x09CD, 0x0020);
  SEQ(0x0915, 0x093C, 0x0301, 0x094D, 0x0301, 0x0937, 0x094D);
  /* VS16 / VS15 / keycap / skin tone. */
  SEQ(0x2764, 0xFE0F, 0x263A, 0xFE0E, 0x0031, 0xFE0F, 0x20E3, 0x41);
  SEQ(0x1F44D, 0x1F3FD, 0x1F44D, 0x200D, 0x1F3FD, 0x41);
  /* Controls, CR LF, prepend, spacing mark. */
  SEQ(0x0D, 0x0A, 0x0D, 0x0D, 0x0A, 0x0A, 0x41, 0x09, 0x0301);
  SEQ(0x0600, 0x0031, 0x0600, 0x0D, 0x0915, 0x0903, 0x0041, 0x0903);
  /* Thai / Tamil / Arabic everyday text. */
  SEQ(0x0E01, 0x0E33, 0x0E40, 0x0E01, 0x0E48, 0x0E32);
  SEQ(0x0B95, 0x0BCD, 0x0BB7, 0x0BBF, 0x0B95);
  SEQ(0x0644, 0x0627, 0x0644, 0x0623, 0x064E, 0x0628);
  /* Out-of-range codepoints mixed in. */
  SEQ(-1, 0x0301, 0x110000, 0x41, 0x7fffffff, 0x200D, 0x1F600);

  /* Deterministic fuzz over class representatives (continuous stateful walks). */
  for (int f = 0; f < 2; f++) {
    enum { N = 200000 };
    static int32_t cps[N];
    uint64_t x = 0x9E3779B97F4A7C15ull + (uint64_t)f;
    for (uint32_t i = 0; i < N; i++) {
      x = x * 6364136223846793005ull + 1442695040888963407ull;
      cps[i] = reps[(x >> 33) % nreps];
    }
    seq(cps, N);
  }

  return fclose(out) == 0 ? 0 : 1;
}
