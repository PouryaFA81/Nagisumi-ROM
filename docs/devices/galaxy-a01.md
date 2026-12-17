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

## Pourya's unit (identified 2026-12-17)

- Fingerprint: `samsung/a01qxx/a01q:12/SP1A.210812.016/A015FXXS6CWG1:user/release-keys`
  — **SM-A015F** (international, dual-SIM class), Android 12, One UI
  Core 4.1, bootloader binary 6, August 2023 security patch.
- A015FXXS6CWG1 is the **final firmware Samsung released for the
  SM-A015F** (September 2023; nothing newer exists). The unit is
  already on "Android 12 latest": no OTA prep is needed, and the
  community GSI flow's vendor requirement is met as-is. Binary 6 is
  both the floor and the ceiling — nothing newer exists, nothing
  older may be flashed.
- Verdict: the best-case unit for this project — the unlockable
  international model, already on the final vendor. The only
  unknowns left are the OEM-unlock toggle / KG state and his CSC.

## Intake checklist (before anything else)

- [x] Exact model: SM-A015F
- [x] Android version + build: Android 12, A015FXXS6CWG1
- [x] Bootloader binary: 6
- [ ] "OEM unlocking" visible in Developer options? (enable Developer options, look only; do not toggle yet)
- [ ] Download Mode status lines recorded (read-only checks below)
- [ ] Service provider software version recorded (Settings → About phone → Software information) to pin the CSC
- [ ] Phone holds nothing needed (unlock wipes it) + microSD card if available
- [ ] Stock restore package downloaded and MD5-verified (below)
- [ ] Safe prep done: phone charged, contents backed up

## Download Mode read-only checks

Enter Download Mode (Vol Up + Vol Down + USB), read the status
lines, change nothing, exit with Vol Down + Power. Record:

- **OEM LOCK**: `ON(L)` means locked but unlockable; `ON(U)` means
  the unlock path is available.
- **KG STATE**: `Prenormal` means KnoxGuard is still in its
  initial waiting period — unlocking then requires a 7-day wait
  with a SIM inserted and network connected. `Checking`/`Normal`
  clears that hurdle.
- **FRP LOCK**: must be off before unlock (remove Google/Samsung
  accounts first).
- **WARRANTY VOID**: `0x0` confirms Knox is still untripped.
- **CURRENT BINARY**: should read Samsung Official on untouched stock.

## Rule: update to Android 12 first

On Android 10 the OEM-unlock path may not appear; unlocking became
available with Android 11 (bootloader binary 4+). Any A01 is
updated to the latest stock Android 12 before an unlock attempt,
and the stock package for that exact build is the restore target.
Pourya's unit already satisfies this rule (final firmware, above).

## Bootloader unlock (owner decision, irreversible costs)

**Timing rule: the unlock happens only as step 1 of the
first-flash session** — after backup, after the MD5-verified
restore package is in hand, and only once a Nagisumi image exists
to flash. Unlocking earlier buys nothing; Knox trips the moment
it happens.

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

Restore package identity for Pourya's unit: full Odin firmware
**A015FXXS6CWG1** (~3.4 GB). AP/BL/CP are identical across
regions; the CSC file depends on his CSC (multi-CSC families OLM
and OJM both carry this build). SamFW package MD5s:

- OLM: `a3f442cdc8f9530623f61eeead938fc1`
- OJM: `786ac4d52f9ac2e6b7441030ee7720ca`

Download the exact-CSC package and verify the MD5 before first
flash. Binary 6 is the floor and the ceiling (anti-rollback
forbids downgrading; nothing newer exists).

1. Download the stock firmware for the exact model/region/CSC at
   the same-or-newer bootloader binary. Verify its hashes before
   first flash.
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
