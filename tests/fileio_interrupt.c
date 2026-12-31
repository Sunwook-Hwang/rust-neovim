// Interrupt a real blocked descriptor operation before making the pipe ready.
#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <stddef.h>
#include <time.h>
#include <unistd.h>

struct worker {
  pthread_t caller;
  int fd;
  int writing;
};

static volatile sig_atomic_t signaled;

static void receive_signal(int sig)
{
  (void)sig;
  signaled = 1;
}

static void pause_briefly(void)
{
  struct timespec delay = { .tv_nsec = 30000000 };
  while (nanosleep(&delay, &delay) < 0 && errno == EINTR) {}
}

static void *interrupt_pipe(void *data)
{
  struct worker *w = data;
  pause_briefly();
  pthread_kill(w->caller, SIGUSR1);
  pause_briefly();
  char block[8192] = { 0 };
  if (w->writing) {
    read(w->fd, block, sizeof(block));
  } else {
    write(w->fd, "R", 1);
  }
  return NULL;
}

typedef ssize_t (*io_fn)(int, void *, size_t);

int interrupt_io(io_fn fn, int writing)
{
  int fds[2];
  if (pipe(fds)) {
    return -1;
  }
  if (writing) {
    int flags = fcntl(fds[1], F_GETFL);
    fcntl(fds[1], F_SETFL, flags | O_NONBLOCK);
    char full[4096] = { 0 };
    while (write(fds[1], full, sizeof(full)) > 0) {}
    while (write(fds[1], full, 1) > 0) {}
    fcntl(fds[1], F_SETFL, flags);
  }
  struct sigaction action = { .sa_handler = receive_signal }, old_action;
  sigemptyset(&action.sa_mask);
  sigaction(SIGUSR1, &action, &old_action);
  sigset_t signal_set, old_mask;
  sigemptyset(&signal_set);
  sigaddset(&signal_set, SIGUSR1);
  pthread_sigmask(SIG_UNBLOCK, &signal_set, &old_mask);
  signaled = 0;
  pthread_t thread;
  struct worker w = { pthread_self(), fds[writing ? 0 : 1], writing };
  int success = 0;
  if (pthread_create(&thread, NULL, interrupt_pipe, &w) == 0) {
    char byte = 'W';
    ssize_t result = fn(fds[writing ? 1 : 0], &byte, 1);
    pthread_join(thread, NULL);
    success = result == 1 && signaled && (writing || byte == 'R');
  }
  pthread_sigmask(SIG_SETMASK, &old_mask, NULL);
  sigaction(SIGUSR1, &old_action, NULL);
  close(fds[0]);
  close(fds[1]);
  return success;
}
