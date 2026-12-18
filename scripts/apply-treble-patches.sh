#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Apply the pinned TrebleDroid Android 13 patchset to a synced
# tree. Run from the tree root after scripts/sync.sh --treble,
# before fetch-prebuilts / build-gsi.
#
# Why this exists: TrebleDroid's a64/cross-version-VNDK support
# is not in vanilla AOSP. Their build route is AOSP + the
# treble_manifest local manifest (sync.sh installs it) + this
# patchset, generated from their forks. The patchset is pinned
# to the ci-20230905 release, the last Android 13 build
# (base android-13.0.0_r73, matching sync.sh --treble), and
# verified against a pinned SHA-256 before anything is applied:
# a mismatch aborts, per this repo's hash rule.
#
# Application semantics follow TrebleDroid's apply-patches.sh
# (per-project `repo sync -l`, skip patches already applied,
# git am with a patch(1) fallback), with one tightening: any
# patch that fails to apply is counted and the script exits
# nonzero, so a half-patched tree cannot drift into a build
# unnoticed. Re-running is safe: already-applied patches are
# skipped. Each patched project is first reset to its synced
# state (matching upstream), so do not run this over hand
# edits you want to keep — commit those elsewhere first.
set -euo pipefail

PATCHES_TAG="ci-20230905"
PATCHES_URL="https://github.com/TrebleDroid/treble_experimentations/releases/download/${PATCHES_TAG}/patches-for-developers.zip"
PATCHES_SHA256="b5b90617c1f6ef79233d65c416c09a397b6fb16d09b1d88b74ff03f23aa4452c"
WORK_DIR=".nagisumi-treble-patches"

fail() { echo "error: $*" >&2; exit 1; }

[ -f build/envsetup.sh ] || fail "not an AOSP tree root (build/envsetup.sh missing); run scripts/sync.sh --treble first"
[ -d device/phh/treble ] || fail "device/phh/treble missing; the TrebleDroid local manifest was not synced (re-run scripts/sync.sh --treble)"
command -v repo >/dev/null 2>&1 || fail "the Android 'repo' tool is not installed"
command -v unzip >/dev/null 2>&1 || fail "unzip is not installed (builder-setup.sh installs it)"
command -v curl >/dev/null 2>&1 || fail "curl is not installed"

mkdir -p "$WORK_DIR"
ZIP="$WORK_DIR/patches-for-developers-${PATCHES_TAG}.zip"
if [ ! -f "$ZIP" ]; then
    echo "downloading TrebleDroid patchset ${PATCHES_TAG}..."
    curl -fL --retry 3 -o "$ZIP.tmp" "$PATCHES_URL"
    mv "$ZIP.tmp" "$ZIP"
fi
echo "verifying patchset SHA-256..."
ACTUAL="$(sha256sum "$ZIP" | awk '{print $1}')"
[ "$ACTUAL" = "$PATCHES_SHA256" ] || fail "patchset hash mismatch: expected $PATCHES_SHA256, got $ACTUAL. Refusing to apply an unverified patchset; delete $ZIP and re-run to re-download"

rm -rf "$WORK_DIR/patches"
unzip -q -o "$ZIP" -d "$WORK_DIR"
[ -d "$WORK_DIR/patches" ] || fail "patchset zip did not contain patches/; refusing to continue"
PATCHES_ABS="$(readlink -f "$WORK_DIR/patches")"

FAILED=0
APPLIED=0
SKIPPED=0
for project in $(cd "$PATCHES_ABS"; echo *); do
    p="$(tr _ / <<<"$project" | sed -e 's;platform/;;g')"
    [ "$p" = build ] && p=build/make
    if [ ! -d "$p" ]; then
        # In the pinned r73 + treble_manifest tree every patched
        # project exists; a missing one means the sync is
        # incomplete, and building anyway would hide it.
        FAILED=$((FAILED + 1))
        echo "failed: project $p not in tree (incomplete sync?)" >&2
        continue
    fi
    repo sync -l --force-sync "$p" >/dev/null 2>&1 || true
    pushd "$p" >/dev/null
    git clean -fdx >/dev/null 2>&1 || true
    git reset --hard >/dev/null 2>&1 || true
    for patch in "$PATCHES_ABS/$project"/*.patch; do
        [ -e "$patch" ] || continue
        # Already applied? A clean reverse dry-run says yes.
        if patch -f -p1 --dry-run -R < "$patch" >/dev/null 2>&1; then
            SKIPPED=$((SKIPPED + 1))
            continue
        fi
        if git apply --check "$patch" 2>/dev/null; then
            git am --quiet "$patch" && APPLIED=$((APPLIED + 1)) || FAILED=$((FAILED + 1))
        elif patch -f -p1 --dry-run < "$patch" >/dev/null 2>&1; then
            git am "$patch" >/dev/null 2>&1 || true
            if patch -f -p1 < "$patch" >/dev/null 2>&1; then
                git add -u
                git am --continue >/dev/null 2>&1 || true
                APPLIED=$((APPLIED + 1))
            else
                git am --abort >/dev/null 2>&1 || true
                FAILED=$((FAILED + 1))
                echo "failed applying $patch (patch fallback)" >&2
            fi
        else
            FAILED=$((FAILED + 1))
            echo "failed applying $patch" >&2
        fi
    done
    popd >/dev/null
done

echo "TrebleDroid patchset ${PATCHES_TAG}: $APPLIED applied, $SKIPPED already present, $FAILED failed."
if [ "$FAILED" -gt 0 ]; then
    fail "$FAILED patch(es) did not apply. The tree is NOT fully patched; do not build yet. Send Muse this output — a failure usually means the AOSP tag moved away from the patchset base (android-13.0.0_r73)."
fi
echo "Next: nagisumi-rom/scripts/fetch-prebuilts.py --abi x86_64, then build-gsi.sh --arch x86_64 --smoke"
