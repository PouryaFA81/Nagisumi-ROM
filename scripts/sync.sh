#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Initialise (or update) an AOSP tree with the Nagisumi local
# manifest. Run from the directory that should become the tree
# root. The Nagisumi-ROM repo is private at baseline time, so
# git needs credentials for github.com.
set -euo pipefail

BRANCH="${NAGISUMI_AOSP_BRANCH:-android17-qpr2-release}"
REPO_ROOT="$(pwd)"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if ! command -v repo >/dev/null 2>&1; then
    echo "error: the Android 'repo' tool is not installed." >&2
    echo "Install it first: https://source.android.com/docs/setup/download" >&2
    exit 1
fi

if [ ! -d .repo ]; then
    echo "repo init: branch $BRANCH"
    repo init -u https://android.googlesource.com/platform/manifest -b "$BRANCH"
fi

mkdir -p .repo/local_manifests
cp "$SCRIPT_DIR/../manifest/nagisumi.xml" .repo/local_manifests/nagisumi.xml

echo "repo sync (this downloads roughly 250 GiB on first run)..."
repo sync -c -j"$(nproc)" --fail-fast

echo "Synced. Next: scripts/fetch-prebuilts.py, then scripts/build-gsi.sh"
echo "Tree root: $REPO_ROOT"
