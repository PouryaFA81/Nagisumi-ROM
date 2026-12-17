# Device bring-up

How a device earns Nagisumi ROM support. Nothing in this document is an
instruction to flash a phone today: the baseline image has not been built
or booted yet, and flashing is always an explicit owner decision on a
spare device — never a daily driver.

## Principles

- **GSI first.** The baseline is one Treble system image. A device is a
  candidate when it is bootloader-unlockable, Treble-compliant, launched
  with Android 9+, and has a known stock-restore path.
- **Exact model or nothing.** Model suffixes matter (a Galaxy A01 is not
  an A01 Core; regional variants differ). Community work on a sibling
  model is not compatibility evidence.
- **Restore path before first boot.** If you cannot return the device to
  stock, you do not flash it. Download the stock firmware and verify the
  restore procedure on paper first.
- **Irreversible costs are stated up front.** On Samsung devices,
  flashing unofficial software trips Knox permanently (Secure Folder and
  Samsung Pay stop working, relocking does not restore them), and recent
  One UI versions may remove OEM unlocking entirely. Those costs are
  accepted in writing, by the owner, before any experiment — or the
  device is not a target.

## Test-phone intake form

Fill this in for the spare test phone before any bring-up work. No serial
numbers, no IMEI — model and software facts only.

```
Device (exact model + suffix):
Region/carrier variant:
Android version it launched with (first API level):
Current Android / vendor patch level:
CPU ABI (arm64-v8a expected):
Bootloader unlock offered by the OEM? (yes/no, method):
Treble enabled? (ro.treble.enabled):
VNDK version (ro.vndk.version):
Dynamic partitions? A/B or A-only?
Stock firmware restore path (tool + source):
Known community ROM/device-tree work for this exact model:
Irreversible costs accepted by owner (Knox, warranty, ...):
```

## Checks (read-only, on the stock device)

```sh
adb shell getprop ro.product.model
adb shell getprop ro.product.cpu.abi
adb shell getprop ro.treble.enabled
adb shell getprop ro.vndk.version
adb shell getprop ro.product.first_api_level
adb shell getprop ro.build.version.security_patch
adb shell getprop ro.boot.dynamic_partitions
adb shell getprop ro.boot.slot_suffix
adb shell lshal | head -50        # HAL inventory for the bring-up notes
```

A GSI requires an unlocked bootloader, full Treble compliance, and a
device that launched with Android 9 (API 28) or higher; the GSI CPU
architecture must match the device
([GSI requirements](https://developer.android.com/topic/generic-system-image)).

## Bring-up order (after the baseline boots on the emulator)

1. Emulator: `nagisumi_gsi_x86_64` boots, launcher is HOME, suite apps
   open, `nagisumid` applies config, terminal starts, guest plan runs.
2. First physical device: the Galaxy A01 test phone —
   `docs/devices/galaxy-a01.md` holds its intake, procedure, and
   restore path. It is an a64 device, so it boots
   `nagisumi_gsi_a64`, not the arm64 image.
   Boot the GSI over its stock vendor partition; record what works
   (display, touch, audio, camera, fingerprint, telephony, Wi-Fi,
   sensors, charging) and what does not, in a per-device note.
3. Per-device fixes land as overlays and vendor quirks in
   `vendor/nagisumi/overlay/` (or a `device/<vendor>/<model>` tree when
   a device graduates), each with the hardware evidence that justified it.
4. Kernel work only where a device needs it and a maintained kernel
   source exists. The ROM does not fork kernels speculatively.

## What "supported" means

A device is listed as supported only after: the GSI boots on it, the
checklist above is recorded, a stock restore has been demonstrated, and
the security-patch level of its vendor base is documented. Anything less
is "experimental" and labelled as such.
