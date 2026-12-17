# SPDX-License-Identifier: GPL-3.0-or-later
# Nagisumi product fragment.
#
# Inherit from a GSI/device product makefile:
#   $(call inherit-product, vendor/nagisumi/nagisumi.mk)
#
# The APKs are prebuilt imports (prebuilt/Android.bp). Fetch them
# first with scripts/fetch-prebuilts.py, which verifies every
# SHA-256 against prebuilt/pins.json and the release catalog.
# APKs are never committed to this repository.

# Launcher (priv-app), suite apps, packs, AI, terminal.
PRODUCT_PACKAGES += \
    NagisumiHome \
    NagisumiFeed \
    NagisumiFiles \
    NagisumiGallery \
    NagisumiMusic \
    NagisumiNearby \
    NagisumiNotes \
    NagisumiOffice \
    NagisumiPlayer \
    NagisumiIcons \
    NagisumiWallpapers \
    Kakehashi \
    Termux

# Rust system core and the framework overlay.
PRODUCT_PACKAGES += \
    nagisumid \
    nagisumi \
    NagisumiFrameworkOverlay

# Privileged-permission allowlist for the launcher (required on
# Android 9+ for every signature|privileged permission it
# requests) and first-boot runtime permission grants.
PRODUCT_COPY_FILES += \
    vendor/nagisumi/permissions/privapp-permissions-nagisumi.xml:$(TARGET_COPY_OUT_SYSTEM)/etc/permissions/privapp-permissions-nagisumi.xml \
    vendor/nagisumi/default-permissions/default-permissions-nagisumi.xml:$(TARGET_COPY_OUT_SYSTEM)/etc/default-permissions/default-permissions-nagisumi.xml

# Declarative config, themes, terminal defaults, daemon init.
PRODUCT_COPY_FILES += \
    vendor/nagisumi/config/nagisumi.toml:$(TARGET_COPY_OUT_SYSTEM)/etc/nagisumi/nagisumi.toml \
    vendor/nagisumi/themes/ink.toml:$(TARGET_COPY_OUT_SYSTEM)/etc/nagisumi/themes/ink.toml \
    vendor/nagisumi/terminal/termux.properties:$(TARGET_COPY_OUT_SYSTEM)/etc/nagisumi/terminal/termux.properties \
    vendor/nagisumi/terminal/colors.properties:$(TARGET_COPY_OUT_SYSTEM)/etc/nagisumi/terminal/colors.properties \
    vendor/nagisumi/init/nagisumid.rc:$(TARGET_COPY_OUT_SYSTEM)/etc/init/nagisumid.rc

# Product identity defaults; device products may override.
PRODUCT_PROPERTY_OVERRIDES += \
    ro.nagisumi.version=0.1.0 \
    ro.nagisumi.channel=stable
