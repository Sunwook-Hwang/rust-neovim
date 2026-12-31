// Appended after the platform's PTY declarations and the original C implementations.
static int (*rust_open)(int *, int *, void *, void *, const void *);
static int (*rust_login)(int, const void *);
static int (*rust_fork)(int *, void *, void *, const void *);

static int open_pair(int rust, int *master, int *slave, struct termios *t, struct winsize *w)
{
  return rust ? rust_open(master, slave, t, w, &reovim_fallback_pty)
              : vim_openpty(master, slave, NULL, t, w);
}

static int checked_child(pid_t p)
{
  int status = 0;
  assert(waitpid(p, &status, 0) == p && WIFEXITED(status));
  return WEXITSTATUS(status);
}

static void test(int rust)
{
  int master, slave;
  struct termios term;
  assert(open_pair(rust, &master, &slave, NULL, NULL) == 0);
  assert(tcgetattr(slave, &term) == 0);
  term.c_lflag &= ~ECHO;
  close(master);
  close(slave);
  for (int i = 0; i < 4; i++) {
    struct sigaction before, after;
    assert(sigaction(SIGCHLD, NULL, &before) == 0);
    struct winsize win = { .ws_row = (unsigned short)(8+i), .ws_col = (unsigned short)(61+i) };
    assert(open_pair(rust, &master, &slave, (i & 1) ? &term : NULL, (i & 2) ? &win : NULL) == 0);
    assert(sigaction(SIGCHLD, NULL, &after) == 0 && before.sa_handler == after.sa_handler);
    struct winsize actual;
    struct termios attrs;
    assert(ioctl(slave, TIOCGWINSZ, &actual) == 0 && tcgetattr(slave, &attrs) == 0);
    assert(!(i & 1) || !(attrs.c_lflag & ECHO));
    assert(!(i & 2) || (actual.ws_row == win.ws_row && actual.ws_col == win.ws_col));
    printf("open %d %d %d %d %d %d\n", i, isatty(slave), ptsname(master) != NULL,
           actual.ws_row, actual.ws_col, !!(attrs.c_lflag & ECHO));
    close(master);
    close(slave);
  }

  // The child obtains a new session and duplicates the slave to all stdio fds.
  struct winsize size = { .ws_row = 39, .ws_col = 121 };
  pid_t p = rust ? rust_fork(&master, &term, &size, &reovim_fallback_pty)
                 : vim_forkpty(&master, NULL, &term, &size);
  assert(p >= 0);
  if (p == 0) {
    struct winsize got;
    if (isatty(0) && isatty(1) && isatty(2) && getsid(0) == getpid()
        && ioctl(0, TIOCGWINSZ, &got) == 0 && got.ws_row == 39 && got.ws_col == 121) {
      (void)write(1, "T", 1);
      _exit(37);
    }
    _exit(9);
  }
  char tag = 0;
  assert(read(master, &tag, 1) == 1 && tag == 'T');
  int status = checked_child(p);
  assert(status == 37);
  close(master);
  printf("fork %c %d\n", tag, status);

  // These checks change the session and fd limit only in the disposable child.
  p = fork();
  assert(p >= 0);
  if (p == 0) {
    int result = rust ? rust_login(-1, &reovim_fallback_pty) : vim_login_tty(-1);
    _exit(result == -1 ? 0 : 1);
  }
  assert(checked_child(p) == 0);
  puts("bad fd rejected");

  p = fork();
  assert(p >= 0);
  if (p == 0) {
    struct rlimit zero = { 0, 0 };
    assert(setrlimit(RLIMIT_NOFILE, &zero) == 0);
    master = 73;
    slave = 89;
    int result = open_pair(rust, &master, &slave, NULL, NULL);
    int fork_result = rust ? rust_fork(&master, NULL, NULL, &reovim_fallback_pty)
                           : vim_forkpty(&master, NULL, NULL, NULL);
    _exit(result == -1 && fork_result == -1 && master == 73 && slave == 89 ? 0 : 1);
  }
  assert(checked_child(p) == 0);
  puts("descriptor exhaustion rejected");
}
void probe_pty_fallback(int rust)
{
  if (rust) {
    rust_open = dlsym(RTLD_DEFAULT, "reovim_vim_openpty");
    rust_login = dlsym(RTLD_DEFAULT, "reovim_vim_login_tty");
    rust_fork = dlsym(RTLD_DEFAULT, "reovim_vim_forkpty");
    assert(rust_open && rust_login && rust_fork);
  }
  test(rust);
  fflush(stdout);
}
