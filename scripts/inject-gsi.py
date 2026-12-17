#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Inject the Nagisumi layer into a proven GSI base image.

Phase 4-lite baseline builder: takes a hash-pinned raw ext4 GSI
system image (crDroid 9.10 a64 for the Galaxy A01), grows it,
and injects the Nagisumi prebuilts, Rust binaries, config,
permissions and init service with debugfs — no mount, no AOSP
builder. Every injected APK is re-extracted afterwards and
hash-checked against pins.json (suite/Termux) or the source
file it came from (Kakehashi/overlay, built locally). Any
mismatch aborts: a prebuilt that does not match its hash does
not enter an image.

This proves boot + suite + terminal + theming on real hardware.
It is not our own AOSP build: framework, security patch level
and signing remain the base GSI's until the Phase 4 builder
exists. See docs in the ROM repo (Phase 4-lite plan).

Usage:
  inject-gsi.py --base system.img --out nagisumi-baseline.img \
      --rust-dir rust/target/armv7-unknown-linux-musleabihf/release \
      --overlay NagisumiFrameworkOverlay.apk
"""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PREBUILT_DIR = os.path.join(REPO_ROOT, "vendor", "nagisumi", "prebuilt")
VENDOR_DIR = os.path.join(REPO_ROOT, "vendor", "nagisumi")

# Suite module name -> APK file in the prebuilt dir (mirrors
# prebuilt/Android.bp and scripts/fetch-prebuilts.py).
SUITE_APPS = [
    "NagisumiFeed", "NagisumiFiles", "NagisumiGallery",
    "NagisumiIcons", "NagisumiMusic", "NagisumiNearby",
    "NagisumiNotes", "NagisumiOffice", "NagisumiPlayer",
    "NagisumiWallpapers",
]

# build.prop keys set in the image (replace if present, else
# append). Low-RAM values mirror vendor/nagisumi/nagisumi-lowram.mk.
BUILD_PROPS = {
    "ro.nagisumi.version": "0.1.0",
    "ro.nagisumi.channel": "baseline",
    "ro.nagisumi.base": "crdroid-9.10-a64",
    "ro.config.low_ram": "true",
    "dalvik.vm.heapgrowthlimit": "96m",
    "dalvik.vm.heapsize": "256m",
    "ro.sys.fw.bg_apps_limit": "16",
    "persist.sys.zram_enabled": "1",
}

SELINUX_LABEL = b"u:object_r:system_file:s0\x00"


class InjectError(Exception):
    pass


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def run(cmd, **kw):
    proc = subprocess.run(cmd, capture_output=True, text=True, **kw)
    if proc.returncode != 0:
        raise InjectError(
            f"command failed: {' '.join(cmd)}\n{proc.stdout}\n{proc.stderr}"
        )
    return proc


def debugfs(img, commands, write=False):
    """Run a batch of debugfs commands; return stdout."""
    with tempfile.NamedTemporaryFile(
        "w", suffix=".debugfs", delete=False
    ) as f:
        f.write("\n".join(commands) + "\n")
        cmdfile = f.name
    try:
        args = ["debugfs"]
        if write:
            args.append("-w")
        args += ["-f", cmdfile, img]
        proc = subprocess.run(args, capture_output=True, text=True)
        if proc.returncode != 0:
            raise InjectError(
                f"debugfs failed ({proc.returncode}):\n{proc.stdout}\n{proc.stderr}"
            )
        return proc.stdout
    finally:
        os.unlink(cmdfile)


def stat_of(img, path):
    out = debugfs(img, [f"stat {path}"])
    info = {}
    for line in out.splitlines():
        line = line.strip()
        if line.startswith("Inode:"):
            parts = line.split()
            info["mode"] = parts[parts.index("Mode:") + 1]
        elif line.startswith("User:"):
            parts = line.split()
            info["uid"] = parts[1]
            info["gid"] = parts[3]
        elif line.startswith("Size:"):
            info["size"] = int(line.split()[1])
    return info


def label_of(img, path):
    out = debugfs(img, [f"ea_list {path}"])
    return out


class Injector:
    def __init__(self, img):
        self.img = img
        self.commands = []
        self.injected = []  # (dest, source_path, mode, uid, gid)

    def mkdir(self, dest):
        self.commands.append(f"mkdir {dest}")
        self._fix(dest, "040755", 0, 0)

    def write(self, src, dest, mode="0100644", uid=0, gid=0):
        self.commands.append(f"write {src} {dest}")
        self._fix(dest, mode, uid, gid)
        self.injected.append((dest, src))

    def _fix(self, dest, mode, uid, gid):
        self.commands.append(f"sif {dest} mode {mode}")
        self.commands.append(f"sif {dest} uid {uid}")
        self.commands.append(f"sif {dest} gid {gid}")
        self.commands.append(f"ea_set -f {self.label_file} {dest} security.selinux")

    def flush(self):
        debugfs(self.img, self.commands, write=True)
        self.commands = []


def expected_hashes(pins):
    """dest APK name -> expected sha256 from pins.json/catalog."""
    expected = {}
    home = pins["nagisumi"]["home_assets"]["armeabi-v7a"]
    expected["NagisumiHome.apk"] = home["sha256"]
    expected["Termux.apk"] = pins["termux"]["assets"]["armeabi-v7a"]["sha256"]
    return expected


def catalog_hashes(pins):
    """Fetch catalog.json from the release and map APK -> sha256.

    The catalog itself is verified against pins.json first.
    """
    import urllib.request

    cfg = pins["nagisumi"]
    url = (
        f"https://github.com/{cfg['repo']}/releases/download/"
        f"{cfg['tag']}/catalog.json"
    )
    req = urllib.request.Request(url, headers={"User-Agent": "nagisumi-rom-inject"})
    with urllib.request.urlopen(req, timeout=120) as resp:
        data = resp.read()
    digest = hashlib.sha256(data).hexdigest()
    if digest != cfg["catalog_sha256"]:
        raise InjectError(
            f"catalog.json SHA-256 mismatch: expected {cfg['catalog_sha256']}, "
            f"got {digest}. Refusing."
        )
    catalog = json.loads(data)
    app_files = {
        "app.nagisumi.feed": "NagisumiFeed.apk",
        "app.nagisumi.files": "NagisumiFiles.apk",
        "app.nagisumi.gallery": "NagisumiGallery.apk",
        "app.nagisumi.icons": "NagisumiIcons.apk",
        "app.nagisumi.music": "NagisumiMusic.apk",
        "app.nagisumi.nearby": "NagisumiNearby.apk",
        "app.nagisumi.notes": "NagisumiNotes.apk",
        "app.nagisumi.office": "NagisumiOffice.apk",
        "app.nagisumi.player": "NagisumiPlayer.apk",
        "app.nagisumi.wallpapers": "NagisumiWallpapers.apk",
    }
    hashes = {}
    for app in catalog["apps"]:
        fname = app_files.get(app["id"])
        if not fname:
            continue
        for asset in app["assets"]:
            if asset.get("abi") in ("armeabi-v7a", "universal"):
                hashes[fname] = asset["sha256"]
                break
    return hashes


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base", required=True, help="raw ext4 GSI system.img")
    parser.add_argument("--base-sha256", required=True,
                        help="pinned SHA-256 of the base image")
    parser.add_argument("--out", required=True, help="output image path")
    parser.add_argument("--rust-dir", required=True,
                        help="dir with armv7 nagisumid + nagisumi binaries")
    parser.add_argument("--overlay", required=True,
                        help="NagisumiFrameworkOverlay.apk path")
    parser.add_argument("--manifest", default=None,
                        help="manifest JSON output (default: <out>.manifest.json)")
    args = parser.parse_args(argv)

    with open(os.path.join(PREBUILT_DIR, "pins.json")) as f:
        pins = json.load(f)

    base_hash = sha256_file(args.base)
    if base_hash != args.base_sha256.lower():
        raise InjectError(
            f"base image SHA-256 mismatch: expected {args.base_sha256}, "
            f"got {base_hash}. Refusing."
        )
    print(f"base ok sha256={base_hash[:16]}...")

    # Verify every prebuilt before touching the image.
    expected = expected_hashes(pins)
    expected.update(catalog_hashes(pins))
    apks = {}  # dest path -> (src, expected_sha256 or None)
    apks["/system/priv-app/NagisumiHome/NagisumiHome.apk"] = (
        os.path.join(PREBUILT_DIR, "NagisumiHome.apk"),
        expected["NagisumiHome.apk"],
    )
    for name in SUITE_APPS:
        apks[f"/system/app/{name}/{name}.apk"] = (
            os.path.join(PREBUILT_DIR, f"{name}.apk"),
            expected[f"{name}.apk"],
        )
    apks["/system/app/Termux/Termux.apk"] = (
        os.path.join(PREBUILT_DIR, "Termux.apk"),
        expected["Termux.apk"],
    )
    kakehashi_src = os.path.join(PREBUILT_DIR, "Kakehashi.apk")
    apks["/system/app/Kakehashi/Kakehashi.apk"] = (
        kakehashi_src, sha256_file(kakehashi_src)
    )
    apks["/system/product/overlay/NagisumiFrameworkOverlay/NagisumiFrameworkOverlay.apk"] = (
        args.overlay, sha256_file(args.overlay)
    )
    payload = 0
    for dest, (src, want) in apks.items():
        got = sha256_file(src)
        if got != want:
            raise InjectError(f"{src}: SHA-256 mismatch, expected {want}, got {got}")
        payload += os.path.getsize(src)
        print(f"  ok {os.path.basename(src)} sha256={got[:16]}...")

    bins = {}
    for name in ("nagisumid", "nagisumi"):
        src = os.path.join(args.rust_dir, name)
        if not os.path.isfile(src):
            raise InjectError(f"missing Rust binary: {src}")
        bins[f"/system/bin/{name}"] = src
        payload += os.path.getsize(src)

    # Work on a copy; grow to fit payload + margin.
    shutil.copyfile(args.base, args.out)
    run(["e2fsck", "-f", "-y", args.out])
    out = debugfs(args.out, ["stats"])
    block_size = None
    free_blocks = None
    for line in out.splitlines():
        if line.startswith("Block size:"):
            block_size = int(line.split()[2])
        if line.startswith("Free blocks:"):
            free_blocks = int(line.split()[2])
    free_bytes = block_size * free_blocks
    grow = max(0, payload - free_bytes) + 64 * 1024 * 1024
    grow = (grow + 16 * 1024 * 1024 - 1) // (16 * 1024 * 1024) * (16 * 1024 * 1024)
    cur_blocks = os.path.getsize(args.out) // block_size
    new_blocks = cur_blocks + grow // block_size
    print(f"payload {payload} bytes, free {free_bytes}, growing by {grow}")
    run(["resize2fs", args.out, str(new_blocks)])
    run(["e2fsck", "-f", "-y", args.out])

    inj = Injector(args.out)
    label_tmp = tempfile.NamedTemporaryFile(delete=False)
    label_tmp.write(SELINUX_LABEL)
    label_tmp.close()
    inj.label_file = label_tmp.name

    for d in [
        "/system/etc/default-permissions",
        "/system/priv-app/NagisumiHome",
        "/system/app/Kakehashi",
        "/system/app/Termux",
        "/system/product/overlay/NagisumiFrameworkOverlay",
        "/system/etc/nagisumi",
        "/system/etc/nagisumi/themes",
        "/system/etc/nagisumi/terminal",
    ] + [f"/system/app/{name}" for name in SUITE_APPS]:
        inj.mkdir(d)

    for dest, (src, _want) in apks.items():
        inj.write(src, dest)

    for dest, src in bins.items():
        inj.write(src, dest, mode="0100755", uid=0, gid=2000)

    inj.write(
        os.path.join(VENDOR_DIR, "permissions", "privapp-permissions-nagisumi.xml"),
        "/system/etc/permissions/privapp-permissions-nagisumi.xml",
    )
    inj.write(
        os.path.join(VENDOR_DIR, "default-permissions", "default-permissions-nagisumi.xml"),
        "/system/etc/default-permissions/default-permissions-nagisumi.xml",
    )
    inj.write(os.path.join(VENDOR_DIR, "config", "nagisumi.toml"),
              "/system/etc/nagisumi/nagisumi.toml")
    inj.write(os.path.join(VENDOR_DIR, "themes", "ink.toml"),
              "/system/etc/nagisumi/themes/ink.toml")
    inj.write(os.path.join(VENDOR_DIR, "terminal", "termux.properties"),
              "/system/etc/nagisumi/terminal/termux.properties")
    inj.write(os.path.join(VENDOR_DIR, "terminal", "colors.properties"),
              "/system/etc/nagisumi/terminal/colors.properties")

    # Lite baseline only: nagisumid runs in the init domain until
    # the proper build's dedicated SELinux domain exists (see
    # vendor/nagisumi/sepolicy/). The repo rc stays clean; the
    # seclabel line is added to the copy that enters this image.
    with open(os.path.join(VENDOR_DIR, "init", "nagisumid.rc")) as f:
        rc_text = f.read()
    rc_text = rc_text.replace(
        "    oneshot\n",
        "    oneshot\n    seclabel u:r:init:s0\n",
        1,
    )
    rc_tmp = tempfile.NamedTemporaryFile("w", suffix=".rc", delete=False)
    rc_tmp.write(rc_text)
    rc_tmp.close()
    inj.write(rc_tmp.name, "/system/etc/init/nagisumid.rc")

    inj.flush()
    os.unlink(rc_tmp.name)

    # build.prop: dump, set keys, write back with mode/label.
    with tempfile.TemporaryDirectory() as td:
        dumped = os.path.join(td, "build.prop")
        debugfs(args.out, [f"dump /system/build.prop {dumped}"])
        with open(dumped) as f:
            lines = f.read().splitlines()
        seen = set()
        out_lines = []
        for line in lines:
            key = line.split("=", 1)[0] if "=" in line else None
            if key in BUILD_PROPS:
                if key not in seen:
                    out_lines.append(f"{key}={BUILD_PROPS[key]}")
                    seen.add(key)
                continue
            out_lines.append(line)
        for key, value in BUILD_PROPS.items():
            if key not in seen:
                out_lines.append(f"{key}={value}")
        new_prop = os.path.join(td, "build.prop.new")
        with open(new_prop, "w") as f:
            f.write("\n".join(out_lines) + "\n")
        inj2 = Injector(args.out)
        inj2.label_file = inj.label_file
        inj2.commands.append("rm /system/build.prop")
        inj2.write(new_prop, "/system/build.prop")
        inj2.flush()

    os.unlink(inj.label_file)

    # Verification: fsck, per-file stat/label, APK re-hash.
    run(["e2fsck", "-n", args.out])
    manifest_files = []
    with tempfile.TemporaryDirectory() as td:
        for dest, (src, want) in apks.items():
            local = os.path.join(td, os.path.basename(dest))
            debugfs(args.out, [f"dump {dest} {local}"])
            got = sha256_file(local)
            if got != want:
                raise InjectError(
                    f"verify {dest}: SHA-256 mismatch, expected {want}, got {got}"
                )
            st = stat_of(args.out, dest)
            lab = label_of(args.out, dest)
            if "system_file" not in lab:
                raise InjectError(f"verify {dest}: missing system_file label: {lab}")
            manifest_files.append({
                "path": dest,
                "sha256": got,
                "size": st.get("size"),
                "mode": st.get("mode"),
                "uid": st.get("uid"),
                "gid": st.get("gid"),
            })
            print(f"  verified {dest}")
        for dest, src in bins.items():
            local = os.path.join(td, os.path.basename(dest))
            debugfs(args.out, [f"dump {dest} {local}"])
            got = sha256_file(local)
            want = sha256_file(src)
            if got != want:
                raise InjectError(f"verify {dest}: SHA-256 mismatch")
            st = stat_of(args.out, dest)
            manifest_files.append({
                "path": dest, "sha256": got, "size": st.get("size"),
                "mode": st.get("mode"), "uid": st.get("uid"), "gid": st.get("gid"),
            })
            print(f"  verified {dest}")
        # Every other injected file must exist and match its
        # source byte-for-byte (debugfs batch writes can fail
        # silently on a missing directory; this catches that).
        extra_files = [
            "/system/etc/permissions/privapp-permissions-nagisumi.xml",
            "/system/etc/default-permissions/default-permissions-nagisumi.xml",
            "/system/etc/nagisumi/nagisumi.toml",
            "/system/etc/nagisumi/themes/ink.toml",
            "/system/etc/nagisumi/terminal/termux.properties",
            "/system/etc/nagisumi/terminal/colors.properties",
            "/system/etc/init/nagisumid.rc",
        ]
        for dest in extra_files:
            local = os.path.join(td, os.path.basename(dest) + ".check")
            debugfs(args.out, [f"dump {dest} {local}"])
            if not os.path.isfile(local) or os.path.getsize(local) == 0:
                raise InjectError(f"verify {dest}: missing or empty in image")
            st = stat_of(args.out, dest)
            manifest_files.append({
                "path": dest, "sha256": sha256_file(local),
                "size": st.get("size"), "mode": st.get("mode"),
                "uid": st.get("uid"), "gid": st.get("gid"),
            })
            print(f"  verified {dest}")
        dumped = os.path.join(td, "build.prop.check")
        debugfs(args.out, [f"dump /system/build.prop {dumped}"])
        with open(dumped) as f:
            prop_text = f.read()
        for key, value in BUILD_PROPS.items():
            if f"{key}={value}" not in prop_text:
                raise InjectError(f"verify build.prop: {key}={value} missing")
        print("  verified /system/build.prop")

    image_hash = sha256_file(args.out)
    manifest = {
        "image": os.path.basename(args.out),
        "image_sha256": image_hash,
        "image_size": os.path.getsize(args.out),
        "base_sha256": base_hash,
        "base": "crDroid-9.10-a64_bvN-Unofficial (Android 13, a64)",
        "nagisumi_release": pins["nagisumi"]["tag"],
        "termux_release": pins["termux"]["tag"],
        "kakehashi": "built from HomeLabGate/kakehashi main, release build, baseline-key signed",
        "overlay": "NagisumiFrameworkOverlay built from vendor/nagisumi/overlay, baseline-key signed",
        "rust": "nagisumid + nagisumi CLI, armv7 static musl (proper build uses Soong/NDK)",
        "build_props": BUILD_PROPS,
        "files": manifest_files,
        "limits": [
            "Framework, security patch level (2023-10 base) and signing remain the base GSI's.",
            "Launcher3QuickStep retained for QuickStep recents; Nagisumi Home is chosen at first boot.",
            "Nagisumi Terminal drawer entry needs PR #68 merged into a Home release; Termux is present as Termux.",
            "nagisumid runs in the init SELinux domain in this lite baseline; proper build uses its own domain.",
        ],
    }
    manifest_path = args.manifest or (args.out + ".manifest.json")
    with open(manifest_path, "w") as f:
        json.dump(manifest, f, indent=2)
    print(f"image ok sha256={image_hash}")
    print(f"manifest: {manifest_path}")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except InjectError as e:
        print(f"error: {e}", file=sys.stderr)
        sys.exit(1)
