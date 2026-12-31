// PGO stage 3c startup tracer (macOS, build time only; never shipped).
//
// Loaded with DYLD_INSERT_LIBRARIES into the stage 3 binary. The main executable's
// `__text` pages are made unreadable; each fault records the address, reopens that
// page, and a helper thread closes reopened pages again every 200 us, so later entries
// fault too. At exit the unslid addresses go to PGO_TRACE_OUT, one hex value per line.
// Code that blocks all signals (libuv's `uv__signal_block_and_lock`) would hang on a fault,
// so the interposed `pthread_sigmask` / `sigprocmask` never block SIGSEGV or SIGBUS.
// Any fault outside `__text` ends tracing: all pages are reopened and the previous
// handlers come back, so the program then behaves as if the tracer were absent.
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/ucontext.h>
#include <unistd.h>
#include <mach-o/dyld.h>
#include <mach-o/getsect.h>

#define PAGE 16384
#define MAX_PCS 400000
#define MAX_PAGES 4096

static uintptr_t lo, hi, slide;
static uintptr_t pcs[MAX_PCS];
static atomic_int npcs;
static atomic_uchar reopened[MAX_PAGES];
static atomic_int stopped;
static struct sigaction prev_bus, prev_segv;
static uintptr_t stop_addr, stop_pc;

static void stop_tracing(void) {
  if (atomic_exchange(&stopped, 1)) return;
  mprotect((void *)lo, hi - lo, PROT_READ | PROT_EXEC);
  sigaction(SIGBUS, &prev_bus, 0);
  sigaction(SIGSEGV, &prev_segv, 0);
}

static void on_fault(int sig, siginfo_t *info, void *uc) {
  (void)sig;
  uintptr_t addr = (uintptr_t)info->si_addr;
  if (addr < lo || addr >= hi || atomic_load(&stopped)) {
    if (!atomic_load(&stopped)) {
      stop_addr = addr;
      stop_pc = (uintptr_t)((ucontext_t *)uc)->uc_mcontext->__ss.__pc;
    }
    stop_tracing();
    return;
  }
  int i = atomic_fetch_add(&npcs, 1);
  if (i < MAX_PCS) pcs[i] = addr - slide;
  uintptr_t page = addr & ~(uintptr_t)(PAGE - 1);
  mprotect((void *)page, PAGE, PROT_READ | PROT_EXEC);
  atomic_store(&reopened[(page - lo) / PAGE], 1);
}

static void *closer(void *arg) {
  (void)arg;
  while (!atomic_load(&stopped)) {
    usleep(200);
    for (uintptr_t page = lo; page < hi && !atomic_load(&stopped); page += PAGE)
      if (atomic_exchange(&reopened[(page - lo) / PAGE], 0)) mprotect((void *)page, PAGE, PROT_NONE);
  }
  return 0;
}

static void dump(void) {
  stop_tracing();
  usleep(1000);
  FILE *out = fopen(getenv("PGO_TRACE_OUT"), "w");
  if (!out) return;
  int n = atomic_load(&npcs);
  for (int i = 0; i < n && i < MAX_PCS; i++) fprintf(out, "%lx\n", (unsigned long)pcs[i]);
  fclose(out);
  if (!stop_addr) return;
  char path[1024];
  snprintf(path, sizeof path, "%s.stop", getenv("PGO_TRACE_OUT"));
  FILE *why = fopen(path, "w");
  if (!why) return;
  fprintf(why, "fault %lx pc %lx unslid %lx after %d\n", (unsigned long)stop_addr, (unsigned long)stop_pc,
          (unsigned long)(stop_pc - slide), n);
  fclose(why);
}

static const sigset_t *keep_faults(const sigset_t *set, sigset_t *copy) {
  if (!set) return set;
  *copy = *set;
  sigdelset(copy, SIGSEGV);
  sigdelset(copy, SIGBUS);
  return copy;
}

static int traced_pthread_sigmask(int how, const sigset_t *set, sigset_t *old) {
  sigset_t copy;
  return pthread_sigmask(how, how == SIG_UNBLOCK ? set : keep_faults(set, &copy), old);
}

static int traced_sigprocmask(int how, const sigset_t *set, sigset_t *old) {
  sigset_t copy;
  return sigprocmask(how, how == SIG_UNBLOCK ? set : keep_faults(set, &copy), old);
}

__attribute__((used, section("__DATA,__interpose"))) static const struct {
  const void *replacement, *original;
} interposers[] = {
    {(const void *)traced_pthread_sigmask, (const void *)pthread_sigmask},
    {(const void *)traced_sigprocmask, (const void *)sigprocmask},
};

__attribute__((constructor)) static void start(void) {
  if (!getenv("PGO_TRACE_OUT")) return;
  const struct mach_header_64 *exe = 0;
  for (uint32_t k = 0; k < _dyld_image_count(); k++) {
    const struct mach_header_64 *h = (const void *)_dyld_get_image_header(k);
    if (h->filetype == MH_EXECUTE) {
      exe = h;
      slide = (uintptr_t)_dyld_get_image_vmaddr_slide(k);
    }
  }
  unsigned long size = 0;
  uint8_t *text = exe ? getsectiondata(exe, "__TEXT", "__text", &size) : 0;
  if (!text) return;
  lo = ((uintptr_t)text + PAGE - 1) & ~(uintptr_t)(PAGE - 1);
  hi = ((uintptr_t)text + size + PAGE - 1) & ~(uintptr_t)(PAGE - 1);
  if (hi <= lo || (hi - lo) / PAGE > MAX_PAGES) return;
  struct sigaction sa;
  memset(&sa, 0, sizeof sa);
  sa.sa_sigaction = on_fault;
  sa.sa_flags = SA_SIGINFO;
  sigaction(SIGBUS, &sa, &prev_bus);
  sigaction(SIGSEGV, &sa, &prev_segv);
  atexit(dump);
  mprotect((void *)lo, hi - lo, PROT_NONE);
  pthread_t thread;
  pthread_create(&thread, 0, closer, 0);
  pthread_detach(thread);
}
