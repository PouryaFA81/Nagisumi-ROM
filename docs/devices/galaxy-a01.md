# Samsung Galaxy A01 (a01q) — test device profile

The project's first physical test target: Pourya's spare Galaxy A01,
currently on untouched stock. **No step in this document runs
without Pourya's explicit flash decision.** This page is the
bring-up record: facts, procedure, risks, and the way back.

## Device facts (verified 2026-12-17)

- Codename `a01q`; Snapdragon 439 (64-bit SoC), 2 GB RAM, 16/32 GB
  eMMC, 720×1520 PLS display, 3000 mAh battery.
- Launched on Android 10; stock updates reach Android 12 (One UI
  Core 4.1). Stock vendor on Android 12 is VNDK 31.
- Stock userspace is **a64**: 32-bit ARM userspace with a 64-bit
  binder interface, A/B system-as-root, Treble-compliant. An arm64
  GSI will not boot on the stock vendor; the correct image class
  is `nagisumi_gsi_a64`. A community 64-bit vendor exists (Route 2)
  but has weaker provenance than stock and is not the default.
- Models: SM-A015F/G/M (international; unlockable in principle) vs
  US carrier variants (SM-A015U/U1/V/A/AZ/T1, SM-S111DL; typically
  no bootloader unlock). The A01 Core (SM-A013x) is a different
  device; its community work proves nothing here.
- The Nagisumi launcher needs API 33, so the first useful target
  is an **Android 13 a64 GSI on the stock VNDK 31 vendor**
  (cross-version GSI; TrebleDroid patchset territory). Android 14+
  on this vendor gets progressively harder.
- Community GSI booting on SM-A015F is proven (TWRP 3.7, GSI via
  fastbootd; Android 13 builds tested with working call audio,
  Wi-Fi/data, GPS, face unlock, DT2W, MTP). Known pain points on
  this hardware class: call-audio routing on some builds, offline
  charging, Bluetooth audio routing, small system partition.

## Intake checklist (before anything else)

- [ ] Exact model (Settings → About phone → Model name, e.g. SM-A015F/DS)
- [ ] Android version + build number (Software information)
- [ ] Bootloader binary version (from the build number)
- [ ] "OEM unlocking" visible in Developer options? (look only; do not toggle yet)
- [ ] Phone holds nothing needed (unlock wipes it) + microSD card if available
- [ ] Matching stock firmware package downloaded and verified (restore path)
- [ ] Safe prep done: official Android 12 OTA installed if offered, phone charged, contents backed up

## Rule: update to Android 12 first

On Android 10 the OEM-unlock path may not appear; unlocking became
available with Android 11 (bootloader binary 4+). The device is
updated to the latest stock Android 12 before any unlock attempt,
and the stock package for that exact build is the restore target.

## Bootloader unlock (owner decision, irreversible costs)

1. Remove Google and Samsung accounts (factory-reset protection).
2. Enable Developer options; turn on the OEM unlocking toggle.
3. Power off; hold Vol Up + Vol Down and connect USB to enter
   Download Mode.
4. Long-press Vol Up, then confirm the unlock.

Costs, stated plainly: the unlock **wipes all data** and
**permanently trips Knox (0x1)** — Samsung Pay, Secure Folder, and
warranty coverage are gone forever, and relocking does not restore
them. This is accepted by the owner in advance, or the device is
not flashed.

## Flash flow (after the explicit decision)

1. Flash TWRP 3.7 (a01q build) via Odin (AP slot), boot recovery.
2. From TWRP, reboot to fastbootd (userspace fastboot).
3. Flash the GSI: `fastboot flash system nagisumi-gsi-a64.img`,
   erase userdata, reboot.
4. First-boot checklist: display/touch, Wi-Fi, mobile data, call
   audio, Bluetooth audio, GPS, camera, charging (incl. offline
   charging), MTP. Record results in this file's device note.

## Known GSI bugs to check on this hardware

- Call-audio routing wrong on some builds (earpiece/speaker).
- Offline charging animation/behaviour broken on some builds.
- Bluetooth audio routing quirks.
- Small system partition: oversized images/GApps overflow. Nagisumi
  ships no GApps; keep the image lean (low-RAM profile).
- 2 GB RAM: the Arch guest is CLI-practical only; expect proot
  syscall overhead to be noticeable.

## Stock restore (Odin)

1. Download the stock firmware for the exact model/region at the
   same-or-newer bootloader binary (anti-rollback forbids
   downgrading the binary). Verify its hashes before first flash.
2. Enter Download Mode (Vol Up + Vol Down + USB).
3. In Odin, load BL / AP / CP / CSC from the stock package and
   start. Download Mode survives system bricks, which is what
   makes the A01 a forgiving test target.
4. After restore, confirm stock boots and record the build here.

## Pre-flash backup checklist

- [ ] Stock firmware package present and verified (above)
- [ ] Personal data backed up off-device (the unlock wipes)
- [ ] Accounts removed (FRP)
- [ ] Battery above 60%, known-good USB cable
- [ ] microSD inserted if available (flashing/backup convenience)
- [ ] This document's intake section complete
- [ ] Owner's explicit flash decision recorded in the tracker
