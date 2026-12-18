#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Initialise (or update) an AOSP tree with the Nagisumi local
# manifest. Run from the directory that should become the tree
# root. The Nagisumi-ROM repo is private at baseline time, so
# git needs credentials for github.com.
#
# Cheap failures are checked before the multi-hour download:
# disk budget for checkout + build output + swap, and GitHub
# auth for the private Nagisumi-ROM project (without it, repo
# sync stalls on that one project after everything else).
# The checkout is shallow (--depth=1, no tags, no clone
# bundles): a full-history TrebleDroid checkout does not fit
# the homelab's 500 GiB disk budget alongside out/ and swap.
set -euo pipefail

BRANCH="${NAGISUMI_AOSP_BRANCH:-android17-qpr2-release}"
MANIFEST_URL="https://android.googlesource.com/platform/manifest"
TREBLE=0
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
            # the A01. TrebleDroid does not publish a full manifest
            # repo: the tree is AOSP plus TrebleDroid/treble_manifest
            # (branch android-13.0) cloned into .repo/local_manifests,
            # then the pinned patchset applied by
            # scripts/apply-treble-patches.sh. (An earlier revision
            # pointed repo init at a nonexistent
            # TrebleDroid/platform_manifest; verified live
            # 2026-12-18, that repo 404s.)
            # The AOSP tag matches the patchset's base
            # (ci-20230905, built on android-13.0.0_r73) so every
            # patch applies to the tree it was cut from; moving to
            # a later r-tag means re-validating the patchset first.
            TREBLE=1
            MANIFEST_URL="https://android.googlesource.com/platform/manifest"
            BRANCH="${NAGISUMI_AOSP_BRANCH:-android-13.0.0_r73}"
            shift ;;
        --branch) BRANCH="$2"; shift 2 ;;
        -h|--help) echo "usage: sync.sh [--for-a01] [--treble] [--branch <branch-or-tag>]"; exit 0 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
REPO_ROOT="$(pwd)"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

fail() { echo "error: $*" >&2; exit 1; }

if ! command -v repo >/dev/null 2>&1; then
    echo "error: the Android 'repo' tool is not installed." >&2
    echo "Install it first: https://source.android.com/docs/setup/download" >&2
    echo "(builder-setup.sh installs it to ~/bin; check that ~/bin is on PATH)" >&2
    exit 1
fi

# Disk budget, checked before downloading anything. A fresh
# tree needs checkout (~150-200 GiB shallow) + first build
# output (~150-200 GiB) + swapfile headroom; an existing
# partial sync only needs room to finish.
FREE_GB="$(df -BG --output=avail . | tail -1 | tr -dc '0-9')"
echo "disk free here: ${FREE_GB} GiB"
if [ ! -d .repo ]; then
    [ "$FREE_GB" -ge 350 ] || fail "fresh sync needs at least 350 GiB free (checkout + build output + swap headroom); have ${FREE_GB} GiB. Free space, move ccache to another disk, or sync on the larger disk"
else
    [ "$FREE_GB" -ge 60 ] || fail "only ${FREE_GB} GiB free; a resumed sync still needs working headroom. Free space before continuing"
fi

# GitHub auth for the private Nagisumi-ROM project in the
# local manifest. GIT_TERMINAL_PROMPT=0 makes this fail in
# seconds instead of hanging on a credential prompt mid-sync.
echo "checking GitHub access for PouryaFA81/Nagisumi-ROM (private)..."
if ! GIT_TERMINAL_PROMPT=0 git ls-remote https://github.com/PouryaFA81/Nagisumi-ROM.git HEAD >/dev/null 2>&1; then
    fail "cannot read PouryaFA81/Nagisumi-ROM over https. Set up auth first: 'gh auth login' (then 'gh auth setup-git'), or an SSH key plus a git url rewrite to ssh. Repo sync would fail on this project after downloading everything else"
fi
echo "GitHub access OK."

# Always (re-)init: repo init on an existing tree updates
# the manifest URL/branch, so switching between --treble and
# a modern branch cannot silently keep syncing the old tree.
echo "repo init: $MANIFEST_URL branch $BRANCH"
repo init -u "$MANIFEST_URL" -b "$BRANCH" --depth=1 --git-lfs

if [ "$TREBLE" = "1" ]; then
    # TrebleDroid's local manifest is itself a git checkout at
    # .repo/local_manifests (manifest.xml + replace.xml). Clone
    # it on first run, fast-forward it on re-runs; our
    # nagisumi.xml then sits alongside as an extra file, which
    # repo accepts.
    if [ -d .repo/local_manifests/.git ]; then
        echo "updating TrebleDroid local manifest (android-13.0)..."
        git -C .repo/local_manifests fetch --quiet origin android-13.0
        git -C .repo/local_manifests checkout --quiet android-13.0
        git -C .repo/local_manifests reset --hard --quiet origin/android-13.0
    else
        echo "cloning TrebleDroid local manifest (android-13.0)..."
        rm -rf .repo/local_manifests
        git clone --quiet -b android-13.0 \
            https://github.com/TrebleDroid/treble_manifest \
            .repo/local_manifests
    fi
    [ -f .repo/local_manifests/manifest.xml ] || fail "TrebleDroid local manifest clone is missing manifest.xml; check network access to github.com/TrebleDroid/treble_manifest"
else
    mkdir -p .repo/local_manifests
fi
cp "$SCRIPT_DIR/../manifest/nagisumi.xml" .repo/local_manifests/nagisumi.xml

SYNC_JOBS="$(nproc)"
[ "$SYNC_JOBS" -gt 8 ] && SYNC_JOBS=8
echo "repo sync: branch $BRANCH, ${SYNC_JOBS} jobs (shallow checkout, roughly 150-200 GiB on first run)..."
repo sync -c -j"$SYNC_JOBS" --fail-fast --no-tags --no-clone-bundle

echo "Synced. Next, from this tree root:"
if [ "$TREBLE" = "1" ]; then
    echo "  nagisumi-rom/scripts/apply-treble-patches.sh   # pinned TrebleDroid patchset, hash-verified"
fi
echo "  nagisumi-rom/scripts/fetch-prebuilts.py --abi x86_64   # emulator milestone first"
echo "  nagisumi-rom/scripts/build-gsi.sh --arch x86_64 --smoke"
echo "  nagisumi-rom/scripts/build-gsi.sh --arch x86_64"
echo "For the A01 build, re-fetch with --abi armeabi-v7a, then build-gsi.sh --arch a64."
if [ "$BRANCH" = "android-13.0.0_r83" ]; then
    echo "note: the a64 build also needs the TrebleDroid patchset for"
    echo "cross-version VNDK; build-gsi.sh checks the SDK level, and"
    echo "patchset integration is tracked in docs/devices/galaxy-a01.md"
fi
echo "Tree root: $REPO_ROOT"
