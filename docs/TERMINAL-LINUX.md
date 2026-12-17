# Terminal and the Linux guest

The ROM ships a real terminal and a real Linux userland. Both are built
by reusing proven projects rather than reinventing them.

## Terminal: Termux as the engine

Writing a terminal emulator is a solved problem, so Nagisumi ROM reuses
[Termux](https://github.com/termux/termux-app) (GPL-3.0) as a prebuilt
system app, pinned by SHA-256 in `vendor/nagisumi/prebuilt/pins.json`
(v0.118.3 at baseline time; hashes taken from the release's own
`sha256sums`). The Nagisumi layer adds only configuration:
`vendor/nagisumi/terminal/` carries the true-black `termux.properties`,
colour scheme, and extra-keys layout, installed as the default Termux
config on first boot. Termux itself is not vendored or forked here; its
source and license live upstream.

Why a system app and not a priv-app: a terminal needs no privileged
permissions, and giving it none keeps the blast radius of a shell exactly
where Android's app sandbox puts it.

## Linux guest: Arch Linux ARM under proot

`nagisumi-linux` (Rust) manages an Arch Linux ARM rootfs under
[proot](https://proot-me.github.io/): a userspace `chroot`/`mount --bind`
implementation using ptrace. No root, no kernel changes, no custom
partitions — the guest lives in `/data/nagisumi/linux/arch` and the ROM
validates that path before anything runs.

Lifecycle is a tested state machine
(`absent → installing → ready → running → stopped`, `failed` requiring an
explicit reset), and every command the guest runs is planned as an argv
vector — never a shell string — so paths and arguments cannot become
shell syntax. Install verifies the rootfs tarball's SHA-256 before
extracting a single byte; a mismatch is a refusal.

```sh
nagisumi linux status   # state, distro, rootfs
nagisumi linux plan     # dry run: prints the exact argv, changes nothing
```

### Honest limits

- **No GPU acceleration.** Android does not expose the GPU to proot
  guests. CLI tools, compilers, servers, and editors are the guest's
  strength; graphical desktops are possible via X11/VNC-style setups but
  software-rendered.
- **No systemd.** proot guests do not run systemd as PID 1 in any
  supported way here. Services are started explicitly, like a container
  you drive by hand.
- **Fake root is not root.** proot's `-0` changes what the guest
  believes about its uid; Android's sandbox still applies. The guest is
  a workspace, not a security boundary — do not run untrusted code next
  to sensitive data and call it isolated.
- **Performance is ptrace-shaped.** Syscall-heavy workloads pay a real
  tax. Native Android apps remain the fast path; the guest is for the
  tools Android does not have.
- **Low-RAM devices (2 GB, Galaxy A01 class): CLI-practical only.**
  Compilers and editors work; anything memory-hungry will swap or
  die. The guest rootfs also competes with 16 GB storage, so the
  low-RAM profile keeps the guest autostart off and the image lean.
- **Rolling means rolling.** Arch updates can break the guest the way
  Arch updates occasionally break Arch. The rootfs is removable and
  reinstallable by design (`failed → reset → install`), and user data
  belongs in the shared directory, not scattered through the rootfs.

## What the guest is for

Development tools (compilers, Rust, Python, git), network utilities,
document processing, and the long tail of Linux software that will never
be Android apps — the Arch spirit, running where it actually works,
instead of pretending Android partitions can roll like Arch.
