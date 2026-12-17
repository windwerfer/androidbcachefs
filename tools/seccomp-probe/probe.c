// SPDX-License-Identifier: GPL-2.0-only
/*
 * Which syscalls does Android let through, refuse with an errno, or kill the
 * process for? Each test runs in a forked child, so a kill only ends the child.
 *
 * Program:          probe [directory for temp files]
 * -DPROBE_LIBRARY:  abfs_probe_run(dir) for an app, see app/main.c
 *
 * One line per test: ok, errno=<NAME>, or killed by SIG<NAME>.
 */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <sched.h>
#include <signal.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <ucontext.h>
#include <unistd.h>
#include <linux/falloc.h>
#include <linux/futex.h>
#include <linux/io_uring.h>
#include <linux/keyctl.h>
#include <linux/membarrier.h>
#include <linux/sched.h>
#ifdef PROBE_LIBRARY
#include <android/log.h>
#endif

/* Exit codes of a child: 0 is ok, 1 to 199 an errno. */
#define SETUP_FAILED 200

static const char *tmp_dir;
static char block[4096] __attribute__((aligned(4096)));

static void line(const char *fmt, ...)
{
	char buf[256];
	va_list ap;

	va_start(ap, fmt);
	vsnprintf(buf, sizeof(buf), fmt, ap);
	va_end(ap);
	puts(buf);
	fflush(stdout);
#ifdef PROBE_LIBRARY
	__android_log_write(ANDROID_LOG_INFO, "abfs-probe", buf);
#endif
}

/* An unlinked temp file. What fails here is not the syscall under test. */
static int temp_file(void)
{
	char path[512];
	int fd;

	snprintf(path, sizeof(path), "%s/abfs-probe.%d", tmp_dir, getpid());
	fd = open(path, O_RDWR | O_CREAT | O_EXCL | O_CLOEXEC, 0600);
	if (fd < 0 || unlink(path) || write(fd, block, sizeof(block)) != sizeof(block))
		_exit(SETUP_FAILED);
	return fd;
}

static long t_io_uring_setup(void)
{
	struct io_uring_params p = { 0 };

	return syscall(__NR_io_uring_setup, 256, &p);
}

/* No ring, so EBADF is the answer of a kernel that was reached. */
static long t_io_uring_enter(void)
{
	return syscall(__NR_io_uring_enter, -1, 0, 0, 0, NULL, 0);
}

static long t_io_uring_register(void)
{
	return syscall(__NR_io_uring_register, -1, IORING_UNREGISTER_BUFFERS, NULL, 0);
}

static void sigsys(int sig, siginfo_t *si, void *ctx)
{
	(void) sig;
	(void) si;
#ifdef __aarch64__
	((ucontext_t *) ctx)->uc_mcontext.regs[0] = -ENOSYS;
#else
	(void) ctx;
	_exit(SETUP_FAILED);
#endif
}

/* Can a process turn the SIGSYS into an errno itself? */
static long t_io_uring_setup_handler(void)
{
	struct sigaction sa = { .sa_sigaction = sigsys, .sa_flags = SA_SIGINFO };

	if (sigaction(SIGSYS, &sa, NULL))
		_exit(SETUP_FAILED);
	return t_io_uring_setup();
}

static long t_keyctl_session(void)
{
	return syscall(__NR_keyctl, KEYCTL_GET_KEYRING_ID, KEY_SPEC_SESSION_KEYRING, 0);
}

static long t_keyctl_user(void)
{
	return syscall(__NR_keyctl, KEYCTL_GET_KEYRING_ID, KEY_SPEC_USER_KEYRING, 0);
}

/* The process keyring goes away with the child. */
static long t_add_key(void)
{
	return syscall(__NR_add_key, "user", "abfs-probe:test", "x", 1, KEY_SPEC_PROCESS_KEYRING);
}

/* No such key, so ENOKEY is the answer of a kernel that was reached. */
static long t_request_key(void)
{
	return syscall(__NR_request_key, "user", "abfs-probe:none", NULL, 0);
}

static long t_membarrier_query(void)
{
	return syscall(__NR_membarrier, MEMBARRIER_CMD_QUERY, 0);
}

static long t_membarrier_register(void)
{
	return syscall(__NR_membarrier, MEMBARRIER_CMD_REGISTER_PRIVATE_EXPEDITED, 0);
}

static long t_membarrier_private(void)
{
	if (t_membarrier_register())
		_exit(SETUP_FAILED);
	return syscall(__NR_membarrier, MEMBARRIER_CMD_PRIVATE_EXPEDITED, 0);
}

static long t_futex(void)
{
	uint32_t word = 0;

	return syscall(__NR_futex, &word, FUTEX_WAKE | FUTEX_PRIVATE_FLAG, 1, NULL, NULL, 0);
}

static long t_preadv2(void)
{
	struct iovec iov = { block, sizeof(block) };

	return syscall(__NR_preadv2, temp_file(), &iov, 1, 0L, 0L, 0);
}

static long t_pwritev2(void)
{
	struct iovec iov = { block, sizeof(block) };

	return syscall(__NR_pwritev2, temp_file(), &iov, 1, 0L, 0L, 0);
}

static long t_pwritev2_sync(void)
{
	struct iovec iov = { block, sizeof(block) };

	return syscall(__NR_pwritev2, temp_file(), &iov, 1, 0L, 0L, RWF_SYNC);
}

static long t_fallocate(void)
{
	return syscall(__NR_fallocate, temp_file(), 0, 0L, 65536L);
}

static long t_fallocate_punch(void)
{
	return syscall(__NR_fallocate, temp_file(),
		       FALLOC_FL_PUNCH_HOLE | FALLOC_FL_KEEP_SIZE, 0L, 4096L);
}

static long t_sched_setaffinity(void)
{
	cpu_set_t set;

	if (sched_getaffinity(0, sizeof(set), &set))
		_exit(SETUP_FAILED);
	return syscall(__NR_sched_setaffinity, 0, sizeof(set), &set);
}

static long t_clone3(void)
{
	struct clone_args args = { .exit_signal = SIGCHLD };
	long pid = syscall(__NR_clone3, &args, sizeof(args));

	if (!pid)
		_exit(0);
	if (pid > 0)
		waitpid(pid, NULL, 0);
	return pid;
}

static int open_direct(void)
{
	char path[512];
	int fd, err;

	snprintf(path, sizeof(path), "%s/abfs-probe.%d", tmp_dir, getpid());
	fd = syscall(__NR_openat, AT_FDCWD, path, O_RDWR | O_CREAT | O_EXCL | O_DIRECT, 0600);
	err = errno;
	unlink(path);	/* also after EINVAL, which can leave the file behind */
	errno = err;
	return fd;
}

static long t_open_direct(void)
{
	return open_direct();
}

static long t_write_direct(void)
{
	int fd = open_direct();

	if (fd < 0)
		_exit(SETUP_FAILED);
	return syscall(__NR_pwrite64, fd, block, sizeof(block), 0L);
}

static const struct {
	const char *name;
	long (*fn)(void);
} tests[] = {
	{ "io_uring_setup",				t_io_uring_setup },
	{ "io_uring_enter(fd -1)",			t_io_uring_enter },
	{ "io_uring_register(fd -1)",			t_io_uring_register },
	{ "io_uring_setup, SIGSYS handler",		t_io_uring_setup_handler },
	{ "keyctl(GET_KEYRING_ID, session)",		t_keyctl_session },
	{ "keyctl(GET_KEYRING_ID, user)",		t_keyctl_user },
	{ "add_key(process keyring)",			t_add_key },
	{ "request_key(no such key)",			t_request_key },
	{ "membarrier(QUERY)",				t_membarrier_query },
	{ "membarrier(REGISTER_PRIVATE_EXPEDITED)",	t_membarrier_register },
	{ "membarrier(PRIVATE_EXPEDITED)",		t_membarrier_private },
	{ "futex(WAKE)",				t_futex },
	{ "preadv2",					t_preadv2 },
	{ "pwritev2",					t_pwritev2 },
	{ "pwritev2(RWF_SYNC)",				t_pwritev2_sync },
	{ "fallocate",					t_fallocate },
	{ "fallocate(PUNCH_HOLE)",			t_fallocate_punch },
	{ "sched_setaffinity",				t_sched_setaffinity },
	{ "clone3",					t_clone3 },
	{ "openat(O_DIRECT)",				t_open_direct },
	{ "pwrite64 on an O_DIRECT file",		t_write_direct },
};

static const char *errno_name(int e)
{
	static char number[16];

	switch (e) {
#define E(x) case x: return #x
	E(EPERM); E(ENOENT); E(EINTR); E(EIO); E(EBADF); E(EAGAIN); E(ENOMEM);
	E(EACCES); E(EFAULT); E(EBUSY); E(EEXIST); E(EINVAL); E(EMFILE); E(ENOSPC);
	E(ESPIPE); E(EROFS); E(ENOSYS); E(EOPNOTSUPP); E(ENOKEY); E(EKEYEXPIRED);
	E(EKEYREVOKED); E(EDQUOT);
#undef E
	}
	snprintf(number, sizeof(number), "%d", e);
	return number;
}

static const char *signal_name(int sig)
{
	static char number[16];

	switch (sig) {
#define S(x) case x: return #x
	S(SIGSYS); S(SIGSEGV); S(SIGABRT); S(SIGBUS); S(SIGILL); S(SIGKILL); S(SIGTRAP);
#undef S
	}
	snprintf(number, sizeof(number), "SIG%d", sig);
	return number;
}

static void run(const char *name, long (*fn)(void))
{
	pid_t pid = fork();
	int status;

	if (!pid) {
		long ret;

		/* An app has bionic's crash handler here, which would write a tombstone. */
		signal(SIGSYS, SIG_DFL);
		errno = 0;
		ret = fn();
		_exit(ret < 0 ? errno : 0);
	}
	if (pid < 0 || TEMP_FAILURE_RETRY(waitpid(pid, &status, 0)) != pid)
		line("%-42s not run: errno=%s", name, errno_name(errno));
	else if (WIFSIGNALED(status))
		line("%-42s killed by %s", name, signal_name(WTERMSIG(status)));
	else if (WEXITSTATUS(status) == SETUP_FAILED)
		line("%-42s not run: the test's preparation failed", name);
	else if (WEXITSTATUS(status))
		line("%-42s errno=%s", name, errno_name(WEXITSTATUS(status)));
	else
		line("%-42s ok", name);
}

/* What the process runs under: "Seccomp: 2" is a filter, 0 is none. */
static void context(void)
{
	char buf[256] = "";
	FILE *f = fopen("/proc/self/status", "re");

	while (f && fgets(buf, sizeof(buf), f))
		if (!strncmp(buf, "Seccomp", 7)) {
			buf[strcspn(buf, "\n")] = 0;
			line("# %s", buf);
		}
	if (f)
		fclose(f);
	f = fopen("/proc/self/attr/current", "re");
	if (f && fgets(buf, sizeof(buf), f)) {
		buf[strcspn(buf, "\n")] = 0;
		line("# uid %d, %s", getuid(), buf);
	}
	if (f)
		fclose(f);
}

void abfs_probe_run(const char *dir)
{
	tmp_dir = dir;
	context();
	for (size_t i = 0; i < sizeof(tests) / sizeof(tests[0]); i++)
		run(tests[i].name, tests[i].fn);
	line("# done");
}

#ifndef PROBE_LIBRARY
int main(int argc, char **argv)
{
	abfs_probe_run(argc > 1 ? argv[1] : ".");
	return 0;
}
#endif
