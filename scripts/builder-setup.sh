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
[ "$RAM_GB" -ge 16 ] || echo "warning: under 16 GiB RAM; even swap-backed builds are unlikely to finish" >&2
[ "$RAM_GB" -ge 32 ] || echo "note: under 32 GiB RAM uses low-RAM mode (swapfile + capped jobs below)" >&2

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
CCACHE_GB=100
[ "$FREE_GB" -lt 600 ] && CCACHE_GB=50
ccache --max-size="${CCACHE_GB}G" >/dev/null
echo "ccache max size set to ${CCACHE_GB}G; build with USE_CCACHE=1 (build-gsi.sh inherits the env)"

echo "== swap (low-RAM builders) =="
# AOSP's hungry steps are parallel javac/R8 and native links. Under
# 64 GiB RAM the build still completes if swap absorbs the spikes and
# parallelism is capped; without swap the OOM killer stops link jobs
# (ninja resumes, but each restart wastes the long tail).
SWAP_GB="$(awk '/SwapTotal/ {printf "%d", $2/1024/1024}' /proc/meminfo)"
if [ "$RAM_GB" -lt 64 ] && [ "$SWAP_GB" -lt 32 ]; then
    SWAP_WANT=48
    if [ "$FREE_GB" -lt 470 ]; then SWAP_WANT=32; fi
    echo "RAM ${RAM_GB} GiB with ${SWAP_GB} GiB swap: creating a ${SWAP_WANT} GiB swapfile"
    if [ ! -f /swapfile-nagisumi ]; then
        $SUDO fallocate -l "${SWAP_WANT}G" /swapfile-nagisumi
        $SUDO chmod 600 /swapfile-nagisumi
        $SUDO mkswap /swapfile-nagisumi >/dev/null
    fi
    $SUDO swapon /swapfile-nagisumi 2>/dev/null || echo "note: swapfile already active or swapon refused; check 'swapon --show'"
    echo "persist it across reboots with:"
    echo "  echo '/swapfile-nagisumi none swap sw 0 0' | sudo tee -a /etc/fstab"
fi

echo "== recommended parallelism =="
# Roughly 4 GiB of RAM+swap headroom per parallel job, capped by cores.
# Cap by RAM, not RAM+swap: swap absorbs spikes, it does not make
# 12 parallel links fit in 24 GiB. 24 GiB RAM -> 6 jobs.
if [ "$RAM_GB" -lt 64 ]; then JOBS_REC=$((RAM_GB / 4)); else JOBS_REC="$(nproc)"; fi
CORES="$(nproc)"
[ "$JOBS_REC" -gt "$CORES" ] && JOBS_REC="$CORES"
[ "$JOBS_REC" -lt 2 ] && JOBS_REC=2
echo "export NAGISUMI_JOBS=$JOBS_REC   # build-gsi.sh honours this"
echo "shared machine (services running)? cap it instead, e.g.:"
echo "  export NAGISUMI_MEM_MAX=13G NAGISUMI_JOBS=4   # leaves services their RAM"

echo "builder setup done. Next:"
echo "  git clone <Nagisumi-ROM> && cd <tree-root>"
echo "  scripts/sync.sh --treble   # TrebleDroid Android 13 tree for A01 + emulator (~250 GiB first sync)"
echo "  scripts/fetch-prebuilts.py # pinned, hash-verified APKs"
echo "  scripts/build-gsi.sh --arch x86_64   # emulator first"
echo "  scripts/build-gsi.sh --arch a64      # A01 target (TrebleDroid patchset)"
