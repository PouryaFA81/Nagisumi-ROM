#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Provision a fresh Ubuntu 22.04/24.04 x86_64 machine as a Nagisumi
# AOSP builder: build dependencies, the Android repo tool, ccache,
# and a printed preflight report. Idempotent; safe to re-run.
#
# After this script: clone Nagisumi-ROM, then from the tree root run
# scripts/sync.sh, scripts/fetch-prebuilts.py, scripts/build-gsi.sh.
#
# Status: written against AOSP's documented requirements and the
# TrebleDroid build notes; not yet exercised on a real builder.
# The first builder run is the verification.
set -euo pipefail

fail() { echo "error: $*" >&2; exit 1; }

[ "$(uname -s)" = "Linux" ] || fail "builder must run Linux (this is $(uname -s))"
[ "$(uname -m)" = "x86_64" ] || fail "builder must be x86_64 (this is $(uname -m))"
command -v apt-get >/dev/null 2>&1 || fail "apt-get not found; this script targets Ubuntu/Debian"

SUDO=""
if [ "$(id -u)" -ne 0 ]; then
    command -v sudo >/dev/null 2>&1 || fail "run as root or install sudo first"
    SUDO="sudo"
fi

echo "== hardware preflight =="
FREE_GB="$(df -BG --output=avail . | tail -1 | tr -dc '0-9')"
RAM_GB="$(awk '/MemTotal/ {printf "%d", $2/1024/1024}' /proc/meminfo)"
echo "disk free here: ${FREE_GB} GiB (need 400+, 500+ with ccache)"
echo "RAM: ${RAM_GB} GiB (need 64 preferred, 32 floor with swap)"
echo "cores: $(nproc)"
[ "$FREE_GB" -ge 400 ] || echo "warning: under 400 GiB free; build-gsi.sh preflight will refuse" >&2
[ "$RAM_GB" -ge 32 ] || echo "warning: under 32 GiB RAM; AOSP link steps will likely fail" >&2

echo "== apt dependencies =="
$SUDO apt-get update
$SUDO apt-get install -y \
    bc bison build-essential ccache curl flex g++-multilib gcc-multilib \
    git git-lfs gnupg gperf imagemagick lib32ncurses-dev lib32readline-dev \
    lib32z1-dev libelf-dev liblz4-tool libncurses5-dev libsdl1.2-dev \
    libssl-dev libxml2 libxml2-utils lzop pngcrush python3 rsync schedtool \
    squashfs-tools unzip xsltproc zip zlib1g-dev openjdk-17-jdk-headless

echo "== repo tool =="
mkdir -p "$HOME/bin"
if [ ! -x "$HOME/bin/repo" ]; then
    curl -fsSL https://storage.googleapis.com/git-repo-downloads/repo -o "$HOME/bin/repo"
    chmod +x "$HOME/bin/repo"
fi
case ":$PATH:" in
    *":$HOME/bin:"*) ;;
    *) echo "note: add ~/bin to PATH (export PATH=\"\$HOME/bin:\$PATH\")" ;;
esac

echo "== git identity (repo sync requires one) =="
git config --global user.name >/dev/null 2>&1 || git config --global user.name "Nagisumi Builder"
git config --global user.email >/dev/null 2>&1 || git config --global user.email "builder@nagisumi.invalid"
git config --global color.ui false

echo "== ccache =="
ccache --max-size=100G >/dev/null
echo "ccache max size set to 100G; build with USE_CCACHE=1 (build-gsi.sh inherits the env)"

echo "== swap hint =="
if [ "$RAM_GB" -lt 64 ]; then
    echo "RAM under 64 GiB: add swap before building, e.g."
    echo "  sudo fallocate -l 64G /swapfile && sudo chmod 600 /swapfile"
    echo "  sudo mkswap /swapfile && sudo swapon /swapfile"
fi

echo "builder setup done. Next:"
echo "  git clone <Nagisumi-ROM> && cd <tree-root>"
echo "  scripts/sync.sh            # ~250 GiB first sync"
echo "  scripts/fetch-prebuilts.py # pinned, hash-verified APKs"
echo "  scripts/build-gsi.sh --arch x86_64   # emulator first"
echo "  scripts/build-gsi.sh --arch a64      # A01 target (TrebleDroid patchset)"
