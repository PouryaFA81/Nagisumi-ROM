#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Initialise (or update) an AOSP tree with the Nagisumi local
# manifest. Run from the directory that should become the tree
# root. The Nagisumi-ROM repo is private at baseline time, so
# git needs credentials for github.com.
set -euo pipefail

BRANCH="${NAGISUMI_AOSP_BRANCH:-android17-qpr2-release}"
MANIFEST_URL="https://android.googlesource.com/platform/manifest"
while [ $# -gt 0 ]; do
    case "$1" in
        --for-a01)
            # A01 baseline: Android 13 (SDK 33) for the VNDK 31 stock
            # vendor. One Android 13 tree serves both the x86_64
            # emulator milestone and the a64 device build, which is
            # what makes a 500 GiB homelab disk workable.
            BRANCH="${NAGISUMI_AOSP_BRANCH:-android-13.0.0_r83}"
            shift ;;
        --treble)
            # a64 (arm32 + 64-bit binder) needs TrebleDroid's patchset;
            # vanilla AOSP 13 does not produce a bootable a64 GSI for
            # the A01. TrebleDroid's android-13.0 manifest is the tree
            # the community A01 builds come from.
            MANIFEST_URL="https://github.com/TrebleDroid/platform_manifest"
            BRANCH="${NAGISUMI_AOSP_BRANCH:-android-13.0}"
            shift ;;
        --branch) BRANCH="$2"; shift 2 ;;
        -h|--help) echo "usage: sync.sh [--for-a01] [--treble] [--branch <branch-or-tag>]"; exit 0 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
REPO_ROOT="$(pwd)"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if ! command -v repo >/dev/null 2>&1; then
    echo "error: the Android 'repo' tool is not installed." >&2
    echo "Install it first: https://source.android.com/docs/setup/download" >&2
    exit 1
fi

if [ ! -d .repo ]; then
    echo "repo init: $MANIFEST_URL branch $BRANCH"
    repo init -u "$MANIFEST_URL" -b "$BRANCH"
fi

mkdir -p .repo/local_manifests
cp "$SCRIPT_DIR/../manifest/nagisumi.xml" .repo/local_manifests/nagisumi.xml

echo "repo sync: branch $BRANCH (this downloads roughly 250 GiB on first run)..."
repo sync -c -j"$(nproc)" --fail-fast

echo "Synced. Next: scripts/fetch-prebuilts.py, then scripts/build-gsi.sh"
if [ "$BRANCH" = "android-13.0.0_r83" ]; then
    echo "note: the a64 build also needs the TrebleDroid patchset for"
    echo "cross-version VNDK; build-gsi.sh checks the SDK level, and"
    echo "patchset integration is tracked in docs/devices/galaxy-a01.md"
fi
echo "Tree root: $REPO_ROOT"
