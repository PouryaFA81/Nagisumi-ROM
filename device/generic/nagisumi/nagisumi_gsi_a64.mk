# SPDX-License-Identifier: GPL-3.0-or-later
# Nagisumi GSI for a64 devices: 32-bit userspace, 64-bit binder,
# A/B system-as-root. The Galaxy A01 (a01q) is the reference
# device for this product; see docs/devices/galaxy-a01.md.
#
# Honest baseline note: a full a64 build on modern AOSP
# branches needs the TrebleDroid patchset (phh compatibility
# fixes for cross-version VNDK and 32-bit userspace on 64-bit
# kernels). These product files are the declarative baseline;
# the patchset integration is Phase 4/5 work, verified on the
# emulator and then on the A01. The first useful target is
# Android 13 (the launcher needs API 33) on a VNDK 31 vendor.
#
# Build: lunch nagisumi_gsi_a64-userdebug && m systemimage

$(call inherit-product, $(SRC_TARGET_DIR)/product/aosp_arm.mk)
$(call inherit-product, device/generic/nagisumi/BoardConfigNagisumi.mk)
$(call inherit-product, vendor/nagisumi/nagisumi.mk)
$(call inherit-product, vendor/nagisumi/nagisumi-lowram.mk)

PRODUCT_NAME := nagisumi_gsi_a64
PRODUCT_DEVICE := generic_arm
PRODUCT_BRAND := Nagisumi
PRODUCT_MODEL := Nagisumi GSI (a64)
PRODUCT_MANUFACTURER := Nagisumi

PRODUCT_PROPERTY_OVERRIDES += \
    ro.nagisumi.gsi.arch=a64
