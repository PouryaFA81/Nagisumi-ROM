# SPDX-License-Identifier: GPL-3.0-or-later
# Low-RAM profile for 2 GB devices (Galaxy A01 class).
# Inherited only by low-RAM products (nagisumi_gsi_a64).
#
# Property tuning here; the rest of the profile is discipline:
# image size (the A01 system partition is small — no GApps, no
# oversized prebuilts), config defaults (Linux guest autostart
# off, OTA checks daily), and the Arch guest treated as
# CLI-practical only on this hardware. See
# docs/devices/galaxy-a01.md.

PRODUCT_PROPERTY_OVERRIDES += \
    ro.config.low_ram=true \
    dalvik.vm.heapgrowthlimit=96m \
    dalvik.vm.heapsize=256m \
    ro.sys.fw.bg_apps_limit=16 \
    persist.sys.zram_enabled=1

# ZRAM sizing itself is a vendor/fstab concern (the GSI does not
# own the vendor partition); the property above records intent
# for device bring-up to wire into the vendor overlay.
