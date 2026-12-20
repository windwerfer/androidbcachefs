# Probe: seccomp on a real tablet (gap G1)

Question: for a syscall Android does not allow, does the process get an errno, so that the engine's fallbacks run, or is
it killed? **An app is killed (SIGSYS), for every io_uring and every keyring syscall.** The other syscalls tested work.

- Device: Lenovo TB336FU, Android 16 (API 36), arm64-v8a, security patch 2026-08-05,
  build `TB336FU:16/BP2A.250605.031.A3/260828_348:user/release-keys`
- Kernel: `5.15.197-android13-8-00005-g2d8ad9139b89-ab15063902`; `/data` is f2fs
- Date: 2026-12-14
- Engine: upstream 11c35f7 + `patches/`

## Commands
The probe code (`tools/seccomp-probe/`) and both scripts were removed after goal 5 (2026-12-20):
this page is the record of the 2026-12-14 run. They are in git history before that removal.
```
scripts/seccomp-probe.sh        # as the shell user, from /data/local/tmp
scripts/seccomp-probe-app.sh    # in an app: APK without Java code, targetSdk 36, minSdk 29
```
Both build `tools/seccomp-probe/probe.c` (NDK r27c, API 29), run it and remove it from the device. Each test is one
syscall in a forked child, which inherits the filter. The app script downloads a JRE and the SDK parts into
`/var/tmp/abfs/` at pinned checksums. It runs the probe like this:
```
adb install -r probe.apk
adb shell am start -W -n org.abfs.seccompprobe/android.app.NativeActivity
adb logcat -d -v raw -T <start time> -s abfs-probe
adb uninstall org.abfs.seccompprobe
```

## Results
| | Shell user | App |
|---|---|---|
| Seccomp (`/proc/self/status`) | 0: no filter | 2: filter, 1 installed |
| uid, SELinux context | 2000, `u:r:shell:s0` | 10368, `u:r:untrusted_app:s0:c112,c257,c512,c768` |

### Shell user
```
io_uring_setup                             ok
io_uring_enter(fd -1)                      errno=EBADF
io_uring_register(fd -1)                   errno=EBADF
io_uring_setup, SIGSYS handler             ok
keyctl(GET_KEYRING_ID, session)            errno=EACCES
keyctl(GET_KEYRING_ID, user)               errno=ENOKEY
add_key(process keyring)                   errno=EACCES
request_key(no such key)                   errno=ENOKEY
membarrier(QUERY)                          ok
membarrier(REGISTER_PRIVATE_EXPEDITED)     ok
membarrier(PRIVATE_EXPEDITED)              ok
futex(WAKE)                                ok
preadv2                                    ok
pwritev2                                   ok
pwritev2(RWF_SYNC)                         ok
fallocate                                  ok
fallocate(PUNCH_HOLE)                      ok
sched_setaffinity                          ok
clone3                                     ok
openat(O_DIRECT)                           ok
pwrite64 on an O_DIRECT file               ok
```

### App
```
io_uring_setup                             killed by SIGSYS
io_uring_enter(fd -1)                      killed by SIGSYS
io_uring_register(fd -1)                   killed by SIGSYS
io_uring_setup, SIGSYS handler             errno=ENOSYS
keyctl(GET_KEYRING_ID, session)            killed by SIGSYS
keyctl(GET_KEYRING_ID, user)               killed by SIGSYS
add_key(process keyring)                   killed by SIGSYS
request_key(no such key)                   killed by SIGSYS
membarrier(QUERY)                          ok
membarrier(REGISTER_PRIVATE_EXPEDITED)     ok
membarrier(PRIVATE_EXPEDITED)              ok
futex(WAKE)                                ok
preadv2                                    ok
pwritev2                                   ok
pwritev2(RWF_SYNC)                         ok
fallocate                                  ok
fallocate(PUNCH_HOLE)                      ok
sched_setaffinity                          ok
clone3                                     ok
openat(O_DIRECT)                           ok
pwrite64 on an O_DIRECT file               ok
```
EBADF and ENOKEY are the expected answers to a file descriptor and a key that do not exist. "SIGSYS handler" is the same
`io_uring_setup`, with a handler in the process that puts `-ENOSYS` in the return register.

## What it means for the engine
In an app the engine must never call `io_uring_setup`, `io_uring_enter`, `io_uring_register`, `keyctl`, `add_key` or
`request_key`: trying them and falling back on an error does not work, as there is no error. Both fallbacks it needs
already exist, but the code only reaches them after the call that kills it. For IO, `init()` in `os/linux_user/blkdev.rs`
calls `IoUring::new(256)` before it settles for synchronous IO, so on Android it has to choose synchronous IO without
asking. For keys, `request_key()` in `os/linux_user/keyring.rs` calls `keyctl` before the passphrase prompt in
`fs/data/checksum.rs` gets its turn, so on Android it has to return ENOKEY at once. That path is taken only for a
filesystem whose key has a passphrase, and only if the opener did not pass the key; an app should pass it, as the prompt
reads a terminal. `revoke_key()` in `checksum.rs` uses the keyring too. A SIGSYS handler would also turn the kill into
ENOSYS, as the test shows, but it applies to the whole app process, so not making the calls is the better choice. Nothing
has to change for what liburcu uses (membarrier, futex), nor for fallocate, O_DIRECT, `sched_setaffinity`, `clone3`,
`preadv2` and `pwritev2`. Patch 0003 stays needed all the same: it is there because bionic has no `pwritev2()` function
before API 33, not because of the filter.

## Limits
- One device and one Android version. The filter belongs to the Android release, so an older one can refuse more; API 29
  to 35 are untested.
- Only the syscalls listed were tested. The engine itself has not run on the device yet, and may use others.
- The files were on `/data`. Nothing here says how an app gets at a block device or at a file on shared storage.
- A run as the shell user proves nothing about an app: it has no filter at all.
