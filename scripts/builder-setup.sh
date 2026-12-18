#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Provision a fresh Ubuntu 22.04/24.04 x86_64 machine as a Nagisumi
# AOSP builder: build dependencies, the Android repo tool, ccache,
# a low-RAM swapfile persisted across reboots, and a printed
# preflight report. Idempotent; safe to re-run.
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
# Measure the home disk: the tree lives under $HOME in the
# runbook layout, whatever directory this script runs from.
FREE_GB="$(df -BG --output=avail "$HOME" | tail -1 | tr -dc '0-9')"
RAM_GB="$(awk '/MemTotal/ {printf "%d", $2/1024/1024}' /proc/meminfo)"
echo "disk free on \$HOME: ${FREE_GB} GiB (need 350+ for sync + build + swap; sync.sh re-checks at the tree root)"
echo "RAM: ${RAM_GB} GiB (64 preferred; 16+ works in low-RAM mode with swap)"
echo "cores: $(nproc)"
echo "root filesystem: $(stat -f -c %T / 2>/dev/null || echo unknown)"
[ "$FREE_GB" -ge 350 ] || echo "warning: under 350 GiB free on \$HOME; sync.sh will refuse a fresh sync there" >&2
[ "$RAM_GB" -ge 16 ] || echo "warning: under 16 GiB RAM; even swap-backed builds are unlikely to finish" >&2
[ "$RAM_GB" -ge 32 ] || echo "note: under 32 GiB RAM uses low-RAM mode (swapfile + capped jobs below)" >&2

echo "== apt dependencies =="
# AOSP's documented Ubuntu list plus the extras TrebleDroid /
# LineageOS builds use. Package names are the ones present on
# both 22.04 and 24.04 (libncurses5-dev was removed in 24.04;
# libncurses-dev covers it). One bad package name aborts the
# whole apt run, so this list stays conservative.
$SUDO apt-get update
$SUDO apt-get install -y \
    bc bison build-essential ccache curl flex fontconfig \
    g++-multilib gcc-multilib git git-lfs gnupg gperf imagemagick \
    libc6-dev-i386 lib32readline-dev lib32z1-dev libelf-dev \
    libgl1-mesa-dev liblz4-tool libncurses-dev libssl-dev \
    libx11-dev libxml2 libxml2-utils lzop pngcrush python3 rsync \
    schedtool squashfs-tools unzip x11proto-core-dev xsltproc zip \
    zlib1g-dev openjdk-17-jdk-headless
git lfs install >/dev/null 2>&1 || true

echo "== repo tool =="
mkdir -p "$HOME/bin"
if [ ! -x "$HOME/bin/repo" ]; then
    curl -fsSL https://storage.googleapis.com/git-repo-downloads/repo -o "$HOME/bin/repo"
    chmod +x "$HOME/bin/repo"
fi
# Make ~/bin stick for future shells (sync.sh and build-gsi.sh
# both require repo on PATH; a note in this script's output is
# too easy to miss in a fresh tmux/SSH session).
if ! grep -qs 'HOME/bin' "$HOME/.bashrc" 2>/dev/null; then
    printf '\n# Nagisumi builder: Android repo tool\nexport PATH="$HOME/bin:$PATH"\n' >> "$HOME/.bashrc"
    echo "added ~/bin to PATH in ~/.bashrc (open a new shell or run: export PATH=\"\$HOME/bin:\$PATH\")"
fi

echo "== git identity (repo sync requires one) =="
git config --global user.name >/dev/null 2>&1 || git config --global user.name "Nagisumi Builder"
git config --global user.email >/dev/null 2>&1 || git config --global user.email "builder@nagisumi.invalid"
git config --global color.ui false

echo "== ccache =="
CCACHE_GB=100
[ "$FREE_GB" -lt 600 ] && CCACHE_GB=50
if [ -n "${CCACHE_DIR:-}" ]; then
    mkdir -p "$CCACHE_DIR"
    CCACHE_DIR="$CCACHE_DIR" ccache --max-size="${CCACHE_GB}G" >/dev/null
    echo "ccache max size set to ${CCACHE_GB}G in $CCACHE_DIR (build-gsi.sh exports USE_CCACHE/CCACHE_EXEC; keep CCACHE_DIR exported for the build shell)"
else
    ccache --max-size="${CCACHE_GB}G" >/dev/null
    echo "ccache max size set to ${CCACHE_GB}G in ~/.ccache (set CCACHE_DIR to another disk to keep the tree disk lean; build-gsi.sh exports USE_CCACHE/CCACHE_EXEC)"
fi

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
        ROOT_FS="$(stat -f -c %T / 2>/dev/null || echo unknown)"
        if [ "$ROOT_FS" = "btrfs" ]; then
            # fallocate swapfiles are refused on btrfs (copy-on-write);
            # mkswapfile creates a NOCOW file correctly.
            $SUDO btrfs filesystem mkswapfile --size "${SWAP_WANT}G" /swapfile-nagisumi \
                || fail "btrfs mkswapfile failed; create the swapfile manually (btrfs filesystem mkswapfile) and re-run"
        else
            $SUDO fallocate -l "${SWAP_WANT}G" /swapfile-nagisumi \
                || $SUDO dd if=/dev/zero of=/swapfile-nagisumi bs=1M count=$((SWAP_WANT * 1024)) status=none
            $SUDO chmod 600 /swapfile-nagisumi
            $SUDO mkswap /swapfile-nagisumi >/dev/null
        fi
    fi
    $SUDO swapon /swapfile-nagisumi 2>/dev/null || echo "note: swapfile already active or swapon refused; check 'swapon --show'"
    # Persist across reboots here, not as a manual follow-up:
    # a reboot without the fstab line silently drops the
    # low-RAM build back under the 32 GiB swap gate.
    if ! grep -qs '^/swapfile-nagisumi[[:space:]]' /etc/fstab; then
        printf '/swapfile-nagisumi none swap sw 0 0\n' | $SUDO tee -a /etc/fstab >/dev/null
        echo "swapfile persisted in /etc/fstab"
    fi
fi

echo "== recommended parallelism =="
# Roughly 4 GiB of RAM headroom per parallel job on a dedicated
# machine, capped by cores. On a shared machine (services
# running), cap memory instead and let build-gsi.sh derive
# jobs from the cap (cap/3): the homelab profile is 13G -> 4.
if [ "$RAM_GB" -lt 64 ]; then JOBS_REC=$((RAM_GB / 4)); else JOBS_REC="$(nproc)"; fi
CORES="$(nproc)"
[ "$JOBS_REC" -gt "$CORES" ] && JOBS_REC="$CORES"
[ "$JOBS_REC" -lt 2 ] && JOBS_REC=2
echo "dedicated machine: export NAGISUMI_JOBS=$JOBS_REC"
echo "shared machine (services running)? cap it instead, e.g.:"
echo "  export NAGISUMI_MEM_MAX=13G   # jobs default to cap/3 (4); services keep the rest"

echo "builder setup done. Next:"
echo "  gh auth login && gh auth setup-git   # Nagisumi-ROM is private; sync needs it"
echo "  git clone https://github.com/PouryaFA81/Nagisumi-ROM.git ~/nagisumi-rom-src"
echo "  mkdir ~/nagisumi-tree && cd ~/nagisumi-tree"
echo "  ~/nagisumi-rom-src/scripts/sync.sh --treble"
echo "  nagisumi-rom/scripts/fetch-prebuilts.py --abi x86_64"
echo "  nagisumi-rom/scripts/build-gsi.sh --arch x86_64 --smoke"
echo "  nagisumi-rom/scripts/build-gsi.sh --arch x86_64"
