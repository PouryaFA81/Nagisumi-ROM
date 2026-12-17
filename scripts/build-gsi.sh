#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Build a Nagisumi GSI system image on a real AOSP builder.
#
# Preflight refuses to start on a machine that cannot finish:
# AOSP needs roughly 400 GiB free disk and 64 GiB RAM class
# hardware. Hosted CI runners and small VMs are rejected here
# on purpose, with the numbers printed.
set -euo pipefail

ARCH="arm64"
VARIANT="userdebug"
while [ $# -gt 0 ]; do
    case "$1" in
        --arch) ARCH="$2"; shift 2 ;;
        --variant) VARIANT="$2"; shift 2 ;;
        -h|--help)
            echo "usage: build-gsi.sh [--arch arm64|x86_64|a64] [--variant userdebug|user]"
            exit 0 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done

case "$ARCH" in arm64|x86_64|a64) ;; *) echo "error: --arch must be arm64, x86_64, or a64" >&2; exit 2 ;; esac
if [ "$ARCH" = "a64" ]; then
    echo "note: a64 builds need the TrebleDroid patchset on modern AOSP branches;" >&2
    echo "      the product files are the declarative baseline (docs/devices/galaxy-a01.md)" >&2
fi
case "$VARIANT" in userdebug|user) ;; *) echo "error: --variant must be userdebug or user" >&2; exit 2 ;; esac

fail() { echo "error: $*" >&2; exit 1; }

[ "$(uname -s)" = "Linux" ] || fail "AOSP builds on Linux only (this is $(uname -s))"
[ "$(uname -m)" = "x86_64" ] || fail "AOSP host must be x86_64 (this is $(uname -m))"
command -v repo >/dev/null 2>&1 || fail "the Android 'repo' tool is not installed"
[ -f build/envsetup.sh ] || fail "not an AOSP tree root (build/envsetup.sh missing); run scripts/sync.sh first"
[ -d vendor/nagisumi ] || fail "vendor/nagisumi missing; is the local manifest synced?"

FREE_GB="$(df -BG --output=avail . | tail -1 | tr -dc '0-9')"
RAM_GB="$(awk '/MemTotal/ {printf "%d", $2/1024/1024}' /proc/meminfo)"
SWAP_GB="$(awk '/SwapTotal/ {printf "%d", $2/1024/1024}' /proc/meminfo)"
echo "preflight: ${FREE_GB} GiB free disk, ${RAM_GB} GiB RAM, ${SWAP_GB} GiB swap, $(nproc) cores"
[ "$FREE_GB" -ge 400 ] || fail "need at least 400 GiB free disk (have ${FREE_GB} GiB)"
# Low-RAM mode: 16-31 GiB RAM completes when swap absorbs link/R8
# spikes and parallelism is capped (see jobs default below). This is
# the homelab profile (24 GiB RAM + 48 GiB NVMe swapfile).
if [ "$RAM_GB" -lt 16 ]; then
    fail "need 16 GiB RAM minimum even with swap (have ${RAM_GB} GiB)"
elif [ "$RAM_GB" -lt 32 ] && [ "$SWAP_GB" -lt 32 ]; then
    fail "low-RAM build needs at least 32 GiB swap (have ${SWAP_GB} GiB); run scripts/builder-setup.sh first"
elif [ "$RAM_GB" -lt 64 ]; then
    echo "warning: low-RAM mode (${RAM_GB} GiB RAM + ${SWAP_GB} GiB swap); expect a slower first build" >&2
fi

# The a64/A01 target is Android 13 (SDK 33) on a VNDK 31 vendor.
# Building it from a modern branch produces the wrong framework for
# the device, so refuse early instead of after hours of compile.
if [ "$ARCH" = "a64" ]; then
    SDK_VER="$(sed -n 's/^PLATFORM_SDK_VERSION := \([0-9]*\).*/\1/p' build/core/version_defaults.mk | head -1)"
    [ "$SDK_VER" = "33" ] || fail "a64 needs an Android 13 (SDK 33) TrebleDroid tree; this tree reports SDK ${SDK_VER:-unknown}. Re-sync with: scripts/sync.sh --treble"
fi

for apk in NagisumiHome.apk Kakehashi.apk Termux.apk; do
    [ -f "vendor/nagisumi/prebuilt/$apk" ] || fail "vendor/nagisumi/prebuilt/$apk missing; run scripts/fetch-prebuilts.py first"
done

TARGET="nagisumi_gsi_${ARCH}-${VARIANT}"
# Low-RAM builders cap parallelism so link/R8 spikes land in swap
# instead of the OOM killer. builder-setup.sh prints a value.
JOBS_ARG=""
if [ -n "${NAGISUMI_JOBS:-}" ]; then
    JOBS_ARG="-j${NAGISUMI_JOBS}"
elif [ "$RAM_GB" -lt 64 ]; then
    JOBS_REC=$((RAM_GB / 4))
    [ "$JOBS_REC" -gt "$(nproc)" ] && JOBS_REC="$(nproc)"
    [ "$JOBS_REC" -lt 2 ] && JOBS_REC=2
    JOBS_ARG="-j${JOBS_REC}"
    echo "low-RAM: defaulting to ${JOBS_ARG} (override with NAGISUMI_JOBS)"
fi
# Shared machines (a homelab hosting services) also cap the build's
# memory with a systemd scope so the build swaps inside its own
# budget instead of evicting services' page cache. Example:
#   NAGISUMI_MEM_MAX=12G NAGISUMI_JOBS=4 scripts/build-gsi.sh --arch a64
RUN_PREFIX=()
if [ -n "${NAGISUMI_MEM_MAX:-}" ]; then
    command -v systemd-run >/dev/null 2>&1 || fail "NAGISUMI_MEM_MAX set but systemd-run not found"
    RUN_PREFIX=(systemd-run --user --scope --quiet
        -p "MemoryMax=${NAGISUMI_MEM_MAX}"
        -p "MemorySwapMax=${NAGISUMI_SWAP_MAX:-48G}"
        -p "CPUWeight=${NAGISUMI_CPU_WEIGHT:-50}")
    echo "memory cap: RAM ${NAGISUMI_MEM_MAX}, swap ${NAGISUMI_SWAP_MAX:-48G} (services keep the rest)"
fi
echo "building $TARGET ${JOBS_ARG}..."
# shellcheck disable=SC1091
source build/envsetup.sh
lunch "$TARGET"
# shellcheck disable=SC2086
"${RUN_PREFIX[@]}" m systemimage $JOBS_ARG

case "$ARCH" in
    a64) OUT_DIR="out/target/product/generic_arm" ;;
    *) OUT_DIR="out/target/product/generic_${ARCH}" ;;
esac
DIST_DIR="dist/nagisumi-gsi-${ARCH}-${VARIANT}"
mkdir -p "$DIST_DIR"
cp "$OUT_DIR/system.img" "$DIST_DIR/"
[ -f "$OUT_DIR/vbmeta.img" ] && cp "$OUT_DIR/vbmeta.img" "$DIST_DIR/" || true
(cd "$DIST_DIR" && sha256sum ./* > SHA256SUMS)

echo "done: $DIST_DIR"
echo "This image has not been boot-tested by this script. Follow docs/DEVICE-BRINGUP.md."
