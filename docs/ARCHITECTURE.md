# Nagisumi ROM architecture

Status: baseline v1. This document describes the system as designed and
coded in this repository. The image has not been built or booted yet;
anything that depends on a running device is marked as such.

## Layer stack

```
┌──────────────────────────────────────────────────────────────┐
│ Apps (Kotlin, reused)                                        │
│ Nagisumi Home · suite apps · Kakehashi · Termux · packs      │
├──────────────────────────────────────────────────────────────┤
│ Nagisumi system layer (this repo)                            │
│ vendor/nagisumi product · overlays · default roles           │
│ nagisumid · nagisumi CLI · nagisumi-linux  (Rust)            │
│ nagisumi.toml declarative config · Ink themes                │
├──────────────────────────────────────────────────────────────┤
│ AOSP GSI system image (Treble)                               │
│ framework · SystemUI · ART · native services                 │
├──────────────────────────────────────────────────────────────┤
│ Vendor partition (device maker's, untouched by the GSI)      │
│ HALs · kernel · firmware                                     │
└──────────────────────────────────────────────────────────────┘
```

The GSI contract is the whole generality strategy: a Generic System Image
is a pure-AOSP system image built to the Treble interface, runnable on
devices that are bootloader-unlocked, fully Treble-compliant, and launched
with Android 9 or higher
([AOSP GSI documentation](https://source.android.com/docs/core/tests/vts/gsi),
[GSI device requirements](https://developer.android.com/topic/generic-system-image)).
The vendor partition — drivers, HALs, kernel — stays the manufacturer's.
That is why one image boots widely and also why camera, fingerprint,
telephony, and similar hardware features are per-device work, not baseline
promises.

## Base and build targets

- Base branch: `android17-qpr2-release` (verified against
  `platform/manifest` refs on 2026-12-17; the newest stable QPR branch,
  and the branch AOSP's GSI patches cherry-pick from). The compliance GSI
  branches (`android14-gsi` is the newest) exist for CTS/VTS, not as a
  product base, so the ROM builds its GSI products from the release branch
  the way community GSIs do.
- Products: `nagisumi_gsi_arm64` (64-bit devices),
  `nagisumi_gsi_x86_64` (emulator), and `nagisumi_gsi_a64` (32-bit
  userspace with 64-bit binder — the Galaxy A01 class; see
  `docs/devices/galaxy-a01.md`), inheriting AOSP's GSI products plus
  `vendor/nagisumi/nagisumi.mk`. AOSP's own GSI targets are named
  `gsi_<arch>-userdebug` and produce `system.img` under
  `out/target/product/generic_<arch>`
  ([building GSIs](https://source.android.com/docs/core/tests/vts/gsi)).
  A full a64 build on modern AOSP branches needs the TrebleDroid
  patchset; the a64 product files are the declarative baseline, and
  the first useful target is Android 13 on a VNDK 31 vendor.
- Architectures: the Rust core builds per product arch from the same
  sources — aarch64 for arm64, `armv7-linux-androideabi` for a64.
  Suite APKs must carry armeabi-v7a native libraries to run on a64;
  `scripts/fetch-prebuilts.py` reports every APK's ABIs and flags
  any that are not a64-ready. Low-RAM products also inherit
  `vendor/nagisumi/nagisumi-lowram.mk` (2 GB tuning, zram intent,
  strict size discipline).
- `scripts/build-gsi.sh` refuses to start on a machine without the disk,
  RAM, and `repo` tool a real build needs. Hosted CI never builds AOSP.

## Why Rust-first, not Rust-only

Measured on 2026-12-17: Nagisumi is 517 Kotlin files (~2.7 MB, 124 test
files); Kakehashi is 75 Kotlin files. Android itself is a Linux kernel
plus native C/C++ services, ART, and a Java/Kotlin framework — apps ship
as DEX running on ART, so a Rust-only OS cannot run Android apps at all.
Rust Android apps exist only as native libraries loaded by a Java activity,
with Java/JNI bridges still required for text input, lifecycle, and
platform services.

So the split is by where each language is actually strongest:

| Layer | Language | Why |
|---|---|---|
| Launcher, suite UI, Kakehashi UI | Kotlin (reused) | Mature, device-verified; Compose, AppWidget hosting, accessibility, RTL, IME have no mature Rust equivalent |
| nagisumid, nagisumi CLI, nagisumi-linux | Rust (new) | Native system code: memory safety, no GC pauses, host-testable with `cargo test`, AOSP supports `rust_binary` in-tree |
| Config/theme/OTA logic, parsers | Rust (new) | Pure logic where correctness and tests matter most |
| Framework, SystemUI, HALs | AOSP as-is | Rewriting them breaks the app ecosystem the ROM exists to run |

Pure logic may move from Kotlin to Rust later, one module at a time, only
when a measured gain beats the JNI cost and the same tests pass on both
sides. That is the Ponytail ladder applied to language choice.

## The Omarchy mapping

Omarchy's model — opinionated defaults, everything customizable, AI as a
system citizen — mapped onto Android:

| Omarchy idea | Nagisumi ROM equivalent |
|---|---|
| Omakase curated setup | `nagisumi.toml` defaults: Ink theme, suite as default apps, AI on, terminal + Linux ready |
| Unified `omarchy` CLI | `nagisumi` command (status, config, theme, linux) |
| Declarative, editable config | One `nagisumi.toml`, validated by `nagisumi-config`; invalid config is refused, never half-applied |
| Themes as data | `themes/*.toml` + RRO overlays; a broken theme falls back to Ink, never bricks the shell |
| Agents as system citizens | Kakehashi preinstalled; `nagisumi status` reports AI state; cloud stays opt-in |
| Arch rolling underneath | Arch Linux ARM guest (pacman, rolling) + app updates via the suite catalog; Android partitions update by signed OTA |
| `omarchy reinstall configs` rollback | Config is one file; `nagisumid` keeps atomic state and recovers corrupt state to safe defaults |

## AI boundary (Kakehashi)

Kakehashi ships in the image as a system app, and its security boundary
does not change inside the ROM:

- Provider API keys and OAuth tokens live only in Kakehashi's
  Keystore-encrypted storage. They never enter the launcher, the daemon,
  or the config file.
- The ROM and suite talk to Kakehashi over the pairing-gated,
  versioned IPC (status / chat / rewrite). External callers never get
  workspace or web tools.
- Cloud rewrite is opt-in (`ai.cloud_rewrite`, default off) and requires
  `ai.enabled`; the config validator enforces that combination.
- On-device voice (the Nagisumi voice stack) works without any provider.

## Configuration and state

- `/data/nagisumi/nagisumi.toml` is the user's declarative config.
  `nagisumi-config` parses a strict TOML subset: unknown keys, duplicate
  keys, bad types, out-of-range values, and path traversal in theme names
  or the Linux rootfs are all rejected with line-numbered errors.
- `nagisumid` applies the config and keeps `/data/nagisumi/state.txt`
  (OTA state, applied theme, config fingerprint). All writes are atomic
  (temp file, fsync, rename, directory fsync). A corrupt state file
  recovers to safe defaults with the error surfaced and the evidence kept.
- The OTA state machine (`idle → checking → downloading → verifying →
  ready`, `failed` on any error) requires an explicit reset after failure;
  the daemon never retry-loops a bad payload. Transport lands with the
  Phase 6 update design in `docs/SECURITY-OTA.md`; until then the daemon
  honestly reports `idle`.

## What is deliberately not here yet

- No device trees, no kernels, no vendor blobs. Phase 5, per device,
  after the baseline boots (see `docs/DEVICE-BRINGUP.md`).
- No OTA server, no signing keys in the repo. Phase 6 decisions, with
  custody rules in `docs/SECURITY-OTA.md`.
- No Google services. The baseline is pure AOSP + Nagisumi; users who need
  GMS can evaluate microG-style options per device later, with the
  Play Integrity honesty in `docs/SECURITY-OTA.md`.
