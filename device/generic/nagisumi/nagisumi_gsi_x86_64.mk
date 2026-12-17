# SPDX-License-Identifier: GPL-3.0-or-later
# Nagisumi GSI for the x86_64 emulator. This is the Phase 4
# first-boot target: nothing touches a physical device until
# this product boots cleanly in the emulator.
#
# Build: lunch nagisumi_gsi_x86_64-userdebug && m systemimage

$(call inherit-product, $(SRC_TARGET_DIR)/product/aosp_x86_64.mk)
$(call inherit-product, device/generic/nagisumi/BoardConfigNagisumi.mk)
$(call inherit-product, vendor/nagisumi/nagisumi.mk)

PRODUCT_NAME := nagisumi_gsi_x86_64
PRODUCT_DEVICE := generic_x86_64
PRODUCT_BRAND := Nagisumi
PRODUCT_MODEL := Nagisumi GSI (x86_64 emulator)
PRODUCT_MANUFACTURER := Nagisumi

PRODUCT_PROPERTY_OVERRIDES += \
    ro.nagisumi.gsi.arch=x86_64
