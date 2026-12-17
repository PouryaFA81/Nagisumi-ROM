# SPDX-License-Identifier: GPL-3.0-or-later
PRODUCT_MAKEFILES := \
    $(LOCAL_DIR)/nagisumi_gsi_arm64.mk \
    $(LOCAL_DIR)/nagisumi_gsi_x86_64.mk \
    $(LOCAL_DIR)/nagisumi_gsi_a64.mk

COMMON_LUNCH_CHOICES := \
    nagisumi_gsi_arm64-userdebug \
    nagisumi_gsi_arm64-user \
    nagisumi_gsi_x86_64-userdebug \
    nagisumi_gsi_x86_64-user \
    nagisumi_gsi_a64-userdebug \
    nagisumi_gsi_a64-user
