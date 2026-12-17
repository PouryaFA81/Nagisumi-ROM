# SPDX-License-Identifier: GPL-3.0-or-later
# Shared Nagisumi GSI board settings. The GSI inherits the AOSP
# generic board configuration for its architecture; this file
# only records Nagisumi-level board choices. Per-device board
# work belongs in device/<vendor>/<model> trees (Phase 5), not
# here.

# The GSI is a system image only: no vendor, boot, or recovery
# images are produced by these products.
TARGET_NO_VENDORIMAGE := true
TARGET_NO_BOOTLOADER := true
TARGET_NO_KERNEL := true

# Treble/GSI identity.
PRODUCT_ENFORCE_ARTIFACT_PATH_REQUIREMENTS := true

# a64 products (32-bit userspace, 64-bit binder) additionally set
# TARGET_USES_64_BIT_BINDER in their device board config; on
# modern AOSP branches a full a64 build also needs the
# TrebleDroid patchset. See nagisumi_gsi_a64.mk.
