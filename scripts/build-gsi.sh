#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Build a Nagisumi GSI system image on a real AOSP builder.
#
# Preflight refuses to start on a machine that cannot finish,
# with the numbers printed. Every check that can fail cheaply
# runs before the multi-hour compile: disk headroom for the
# build output (not the whole checkout, which sync already
# paid for), RAM/swap, the a64 tree's SDK level, and every
# prebuilt APK's presence and native ABI for the target arch.
#
# --smoke runs lunch plus the small Nagisumi modules only
# (Rust binaries, framework overlay, prebuilt imports). It
# catches product/Soong/prebuilt wiring errors in minutes
# instead of hours into a full systemimage build. Run it
# after every sync, before the first full build.
set -euo pipefail

ARCH="arm64"
VARIANT="userdebug"
SMOKE=0
while [ $# -gt 0 ]; do
    case "$1" in
        --arch) ARCH="$2"; shift 2 ;;
        --variant) VARIANT="$2"; shift 2 ;;
        --smoke) SMOKE=1; shift ;;
        -h|--help)
            echo "usage: build-gsi.sh [--arch arm64|x86_64|a64] [--variant userdebug|user] [--smoke]"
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
command -v repo >/dev/null 2>&1 || fail "the Android 'repo' tool is not installed (builder-setup.sh installs it to ~/bin; is ~/bin on PATH?)"
[ -f build/envsetup.sh ] || fail "not an AOSP tree root (build/envsetup.sh missing); run scripts/sync.sh first"
[ -d vendor/nagisumi ] || fail "vendor/nagisumi missing; is the local manifest synced?"

FREE_GB="$(df -BG --output=avail . | tail -1 | tr -dc '0-9')"
RAM_GB="$(awk '/MemTotal/ {printf "%d", $2/1024/1024}' /proc/meminfo)"
SWAP_GB="$(awk '/SwapTotal/ {printf "%d", $2/1024/1024}' /proc/meminfo)"
echo "preflight: ${FREE_GB} GiB free disk, ${RAM_GB} GiB RAM, ${SWAP_GB} GiB swap, $(nproc) cores"

# Disk: the 400 GiB AOSP figure is checkout + first build
# output, and sync.sh already spent the checkout part before
# this script runs. Gating on 400 GiB free here would refuse
# every correctly synced homelab (500 GiB free at setup minus
# swapfile minus a ~180 GiB checkout leaves ~270 GiB). Gate
# instead on what this build still needs: a first build
# grows out/ by roughly 150-200 GiB; an incremental build
# needs working headroom only.
case "$ARCH" in
    a64) OUT_DIR="out/target/product/generic_arm" ;;
    *) OUT_DIR="out/target/product/generic_${ARCH}" ;;
esac
if [ -d "$OUT_DIR" ]; then
    [ "$FREE_GB" -ge 40 ] || fail "incremental build needs at least 40 GiB free disk headroom (have ${FREE_GB} GiB); free space or move ccache to another disk"
else
    [ "$FREE_GB" -ge 180 ] || fail "first build needs at least 180 GiB free disk for out/ (have ${FREE_GB} GiB). The checkout is already synced; if this is a fresh tree, sync.sh checks the full 350+ GiB budget before downloading"
fi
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

# Every prebuilt the product packages must exist, and any APK
# carrying native libraries must carry this arch's ABI. The
# fetch default (arm64-v8a) is wrong for both the x86_64
# emulator milestone and the a64 A01 build; catching that
# here costs seconds, catching it in Soong or on the emulator
# costs a build. Fetch per arch:
#   x86_64 -> fetch-prebuilts.py --abi x86_64
#   a64    -> fetch-prebuilts.py --abi armeabi-v7a
#   arm64  -> fetch-prebuilts.py --abi arm64-v8a
PREBUILT_DIR="vendor/nagisumi/prebuilt"
for apk in NagisumiHome.apk NagisumiFeed.apk NagisumiFiles.apk \
           NagisumiGallery.apk NagisumiMusic.apk NagisumiNearby.apk \
           NagisumiNotes.apk NagisumiOffice.apk NagisumiPlayer.apk \
           NagisumiIcons.apk NagisumiWallpapers.apk Kakehashi.apk \
           Termux.apk; do
    [ -f "$PREBUILT_DIR/$apk" ] || fail "$PREBUILT_DIR/$apk missing; run scripts/fetch-prebuilts.py (from this tree's nagisumi-rom/scripts/) first"
done
case "$ARCH" in
    x86_64) WANT_ABI="x86_64" ;;
    a64) WANT_ABI="armeabi-v7a" ;;
    arm64) WANT_ABI="arm64-v8a" ;;
esac
python3 - "$PREBUILT_DIR" "$WANT_ABI" <<'PYEOF' || fail "prebuilt ABI check failed for $ARCH (want $WANT_ABI); re-fetch with fetch-prebuilts.py --abi $WANT_ABI"
import os, sys, zipfile
prebuilt, want = sys.argv[1], sys.argv[2]
bad = []
for name in sorted(os.listdir(prebuilt)):
    if not name.endswith(".apk"):
        continue
    try:
        with zipfile.ZipFile(os.path.join(prebuilt, name)) as zf:
            abis = sorted({n.split("/")[1] for n in zf.namelist()
                           if n.startswith("lib/") and n.count("/") >= 2})
    except zipfile.BadZipFile:
        bad.append(f"{name}: not a valid APK (zip)")
        continue
    if abis and want not in abis:
        bad.append(f"{name}: native ABIs {abis}, no {want}")
    else:
        print(f"  ok {name} ({', '.join(abis) if abis else 'no native libs'})")
for line in bad:
    print(f"  FAIL {line}", file=sys.stderr)
sys.exit(1 if bad else 0)
PYEOF

TARGET="nagisumi_gsi_${ARCH}-${VARIANT}"
# Low-RAM builders cap parallelism so link/R8 spikes land in swap
# instead of the OOM killer. builder-setup.sh prints a value.
# When a memory cap is set, jobs derive from the cap (roughly
# 3 GiB per job), not from total RAM: 5 jobs inside a 13 GiB
# cap thrash even though 22 GiB of RAM would suggest 5.
JOBS_ARG=""
if [ -n "${NAGISUMI_JOBS:-}" ]; then
    JOBS_ARG="-j${NAGISUMI_JOBS}"
elif [ -n "${NAGISUMI_MEM_MAX:-}" ]; then
    CAP_GB="$(printf '%s' "$NAGISUMI_MEM_MAX" | tr -dc '0-9')"
    JOBS_REC=$((CAP_GB / 3))
    [ "$JOBS_REC" -gt "$(nproc)" ] && JOBS_REC="$(nproc)"
    [ "$JOBS_REC" -lt 2 ] && JOBS_REC=2
    JOBS_ARG="-j${JOBS_REC}"
    echo "memory cap ${NAGISUMI_MEM_MAX}: defaulting to ${JOBS_ARG} (override with NAGISUMI_JOBS)"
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
#   NAGISUMI_MEM_MAX=13G scripts/build-gsi.sh --arch a64
RUN_PREFIX=()
if [ -n "${NAGISUMI_MEM_MAX:-}" ]; then
    command -v systemd-run >/dev/null 2>&1 || fail "NAGISUMI_MEM_MAX set but systemd-run not found"
    # Prove the user scope works now, not after lunch: an SSH
    # session without a user manager (no lingering) fails here
    # with a clear message instead of mid-build.
    systemd-run --user --scope --quiet true 2>/dev/null \
        || fail "systemd-run --user scope does not work in this session. Log in on the console, or run: loginctl enable-linger \$USER, then retry"
    RUN_PREFIX=(systemd-run --user --scope --quiet
        -p "MemoryMax=${NAGISUMI_MEM_MAX}"
        -p "MemorySwapMax=${NAGISUMI_SWAP_MAX:-48G}"
        -p "CPUWeight=${NAGISUMI_CPU_WEIGHT:-50}")
    echo "memory cap: RAM ${NAGISUMI_MEM_MAX}, swap ${NAGISUMI_SWAP_MAX:-48G} (services keep the rest)"
fi
# The build itself runs through bash -c that re-sources
# envsetup inside the scope: `m` and `lunch` are shell
# functions, and systemd-run can only exec real binaries —
# passing `m` to it directly fails with "Failed to find
# executable m" on exactly the capped homelab path.
run_m() {
    "${RUN_PREFIX[@]}" bash -c \
        'source build/envsetup.sh >/dev/null && lunch "$1" >/dev/null && shift && m "$@"' \
        _ "$TARGET" "$@"
}
# ccache: AOSP 13 needs both USE_CCACHE=1 and CCACHE_EXEC.
# Default them on when ccache is installed so a forgotten
# export does not silently cost the incremental-build win.
if command -v ccache >/dev/null 2>&1; then
    export USE_CCACHE="${USE_CCACHE:-1}"
    export CCACHE_EXEC="${CCACHE_EXEC:-$(command -v ccache)}"
    echo "ccache: USE_CCACHE=$USE_CCACHE CCACHE_EXEC=$CCACHE_EXEC CCACHE_DIR=${CCACHE_DIR:-~/.ccache}"
fi
# shellcheck disable=SC1091
source build/envsetup.sh
lunch "$TARGET"

if [ "$ARCH" = "a64" ]; then
    BINDER64="$(get_build_var TARGET_USES_64_BIT_BINDER 2>/dev/null || echo unknown)"
    [ "$BINDER64" = "true" ] || fail "a64 product reports TARGET_USES_64_BIT_BINDER=$BINDER64; the A01 needs 64-bit binder on its 32-bit userspace. Product wiring is wrong; do not build"
    echo "a64 check: TARGET_USES_64_BIT_BINDER=true, SDK 33"
fi

if [ "$SMOKE" = "1" ]; then
    echo "smoke: building Nagisumi modules only (no systemimage)..."
    # shellcheck disable=SC2086
    run_m nagisumid nagisumi NagisumiFrameworkOverlay \
        NagisumiHome Kakehashi Termux $JOBS_ARG
    echo "smoke OK: product, Rust, overlay and prebuilt wiring compile."
    echo "Next: scripts/build-gsi.sh --arch $ARCH (full systemimage)"
    exit 0
fi

echo "building $TARGET ${JOBS_ARG}..."
# shellcheck disable=SC2086
run_m systemimage $JOBS_ARG

[ -f "$OUT_DIR/system.img" ] || fail "build finished but $OUT_DIR/system.img is missing"
if [ "$ARCH" = "a64" ]; then
    # Galaxy A01 stock system partition size. An image larger
    # than this cannot be flashed; fail here, not at the
    # flash session.
    A01_SYSTEM_BYTES=2481610752
    IMG_BYTES="$(stat -c %s "$OUT_DIR/system.img")"
    echo "a64 system.img: ${IMG_BYTES} bytes (A01 system partition: ${A01_SYSTEM_BYTES})"
    [ "$IMG_BYTES" -le "$A01_SYSTEM_BYTES" ] || fail "a64 system.img exceeds the Galaxy A01 system partition; trim prebuilts or the low-RAM profile before flashing"
fi
DIST_DIR="dist/nagisumi-gsi-${ARCH}-${VARIANT}"
mkdir -p "$DIST_DIR"
cp "$OUT_DIR/system.img" "$DIST_DIR/"
[ -f "$OUT_DIR/vbmeta.img" ] && cp "$OUT_DIR/vbmeta.img" "$DIST_DIR/" || true
(cd "$DIST_DIR" && sha256sum ./* > SHA256SUMS)

echo "done: $DIST_DIR"
echo "This image has not been boot-tested by this script. Follow docs/DEVICE-BRINGUP.md."
