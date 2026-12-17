# SPDX-License-Identifier: GPL-3.0-or-later
# Nagisumi GSI for arm64 Treble devices.
#
# Inherits the AOSP arm64 GSI product (system-as-root, 64-bit
# binder, VNDK enforcement) and layers vendor/nagisumi on top.
# Build: lunch nagisumi_gsi_arm64-userdebug && m systemimage

$(call inherit-product, $(SRC_TARGET_DIR)/product/aosp_arm64.mk)
$(call inherit-product, device/generic/nagisumi/BoardConfigNagisumi.mk)
$(call inherit-product, vendor/nagisumi/nagisumi.mk)

PRODUCT_NAME := nagisumi_gsi_arm64
PRODUCT_DEVICE := generic_arm64
PRODUCT_BRAND := Nagisumi
PRODUCT_MODEL := Nagisumi GSI (arm64)
PRODUCT_MANUFACTURER := Nagisumi

PRODUCT_PROPERTY_OVERRIDES += \
    ro.nagisumi.gsi.arch=arm64
