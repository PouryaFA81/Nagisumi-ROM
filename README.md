# Nagisumi ROM

A calm, true-black, AI-first custom ROM: the Nagisumi launcher and app suite as the
operating system, with a built-in terminal, a real Linux guest, and one declarative
config file for the whole system.

**Status: baseline v1 — code and build definitions, not yet a flashable image.**
This repository contains everything needed to build a Nagisumi Generic System
Image (GSI) on a real AOSP builder: the vendor product layer, GSI product
definitions, the Rust system core, the terminal/Linux integration, and the docs.
No image has been built or booted yet, and nothing here should be flashed until
the Phase 4 first-boot work in the project tracker is done. CI on this repo
validates the baseline (Rust tests, config validation, product sanity checks);
it does not build AOSP, because hosted runners cannot.

## The idea

Nagisumi ROM takes Omarchy's product model — an opinionated system where the
choices are made for you, beautifully, and every choice is still yours to
change — and applies it to Android:

- **Omakase defaults.** True-black Ink theme, the Nagisumi suite as the
  default apps, Kakehashi AI ready on first boot, a terminal and an Arch Linux
  guest one command away. Change any of it in one file: `nagisumi.toml`.
- **One command.** `nagisumi status`, `nagisumi theme set paper`,
  `nagisumi linux plan` — the whole system has a front door.
- **AI as a system citizen.** Kakehashi ships in the image. Your provider keys
  never leave Kakehashi; the ROM talks to it over the same pairing-gated
  interface as the apps do, and cloud features stay opt-in.
- **A real terminal and a real Linux.** Termux is the terminal engine;
  `nagisumi-linux` manages an Arch Linux ARM guest under proot — rolling,
  pacman, your tools — without root and without touching Android partitions.
- **GSI-first.** One system image for Treble devices, so the baseline is
  general. Per-device and per-kernel work comes after the baseline boots.

## Rust-first, not Rust-only

All new native and system code in this repo is Rust: `nagisumid` (config,
themes, OTA state), the `nagisumi` CLI, and `nagisumi-linux` (guest
lifecycle). The launcher and suite stay Kotlin — they are mature,
device-verified Android apps, and rewriting them in Rust would trade working
platform features for no visible gain. See `docs/ARCHITECTURE.md` for the
measured reasoning.

## Layout

- `vendor/nagisumi/` — the AOSP product layer: packages, permissions,
  overlays, terminal config, the default `nagisumi.toml`, themes.
- `device/generic/nagisumi/` — GSI product definitions
  (`nagisumi_gsi_arm64`, `nagisumi_gsi_x86_64`, `nagisumi_gsi_a64`
  for 32-bit-userspace/64-bit-binder devices like the Galaxy A01,
  the first test target — see `docs/devices/galaxy-a01.md`).
- `rust/` — the Rust workspace (std-only core logic, host-tested in CI).
- `scripts/` — fetch hash-verified prebuilts, sync and build a GSI on a real
  builder, and `check.py` (the same sanity checks CI runs).
- `manifest/` — the local manifest that drops this repo into an AOSP tree.
- `docs/` — architecture, device bring-up, security/OTA, terminal/Linux.

## Building (on a real builder)

You need a Linux machine with roughly 400 GiB free disk and 64 GiB RAM class
hardware; AOSP is not small and this repo will not pretend otherwise.

```sh
scripts/sync.sh            # repo init/sync of the AOSP base + this manifest
scripts/fetch-prebuilts.py # download + SHA-256-verify the suite/Termux APKs
scripts/build-gsi.sh       # preflight, lunch, build systemimage, collect hashes
```

Details and the honest limits are in `docs/DEVICE-BRINGUP.md` and
`docs/SECURITY-OTA.md`.

## Contributing

See `CONTRIBUTING.md`. The short version: reuse before writing, minimum code
that works, tests for anything stateful or security-relevant, and never claim
a device works until it has booted.

## License

GPL-3.0-or-later. See `LICENSE` and `NOTICE`.
