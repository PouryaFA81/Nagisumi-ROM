#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Fetch the prebuilt APKs for a Nagisumi ROM image build.

Every download is verified against a pinned SHA-256 before it is
accepted: the Nagisumi release catalog is verified against
pins.json, then each APK against the catalog; Termux against its
pinned release hashes. A mismatch aborts the fetch and leaves no
partial file behind. APKs land in vendor/nagisumi/prebuilt/ and
are never committed.

Kakehashi has no release APK yet (checked 2026-12-17). This
script says so and prints build-from-source instructions instead
of inventing a download URL. Pass --skip-kakehashi to fetch the
rest while a Kakehashi build is prepared separately.
"""

import argparse
import hashlib
import io
import json
import os
import sys
import urllib.request
import zipfile

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PREBUILT_DIR = os.path.join(REPO_ROOT, "vendor", "nagisumi", "prebuilt")
PINS_PATH = os.path.join(PREBUILT_DIR, "pins.json")

# Catalog app id -> prebuilt file name declared in Android.bp.
APP_FILES = {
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


class FetchError(Exception):
    pass


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def download(url: str) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": "nagisumi-rom-fetch"})
    with urllib.request.urlopen(req, timeout=120) as resp:
        return resp.read()


def release_url(repo: str, tag: str, filename: str) -> str:
    return f"https://github.com/{repo}/releases/download/{tag}/{filename}"


ABI_WARNINGS = []


def check_apk_abis(dest_name: str, data: bytes) -> None:
    """Report the native ABIs an APK carries. An APK with native
    libraries but no armeabi-v7a build cannot run its native code
    on a64 devices (Galaxy A01 class) and is flagged not
    a64-ready. Pure Kotlin/Java APKs (no lib/ entries) run
    anywhere and are reported as such."""
    try:
        with zipfile.ZipFile(io.BytesIO(data)) as zf:
            abis = sorted({
                name.split("/")[1]
                for name in zf.namelist()
                if name.startswith("lib/") and name.count("/") >= 2
            })
    except zipfile.BadZipFile:
        raise FetchError(f"{dest_name} is not a valid APK (zip) file")
    if not abis:
        print(f"    abis: none (no native libs; runs on a64)")
        return
    print(f"    abis: {', '.join(abis)}")
    if "armeabi-v7a" not in abis:
        msg = f"{dest_name} has native libs but no armeabi-v7a build: NOT a64-ready"
        ABI_WARNINGS.append(msg)
        print(f"    WARNING: {msg}")


def accept(dest_name: str, data: bytes, expected_sha256: str, dry_run: bool) -> None:
    actual = sha256_hex(data)
    if actual != expected_sha256.lower():
        raise FetchError(
            f"SHA-256 mismatch for {dest_name}: expected {expected_sha256}, got {actual}. "
            "Refusing the file."
        )
    check_apk_abis(dest_name, data)
    if dry_run:
        print(f"  ok (dry run) {dest_name} sha256={actual[:16]}...")
        return
    dest = os.path.join(PREBUILT_DIR, dest_name)
    tmp = dest + ".tmp"
    with open(tmp, "wb") as f:
        f.write(data)
    os.replace(tmp, dest)
    print(f"  ok {dest_name} ({len(data)} bytes, sha256={actual[:16]}...)")


def pick_asset(assets, abi):
    for wanted in (abi, "universal"):
        for asset in assets:
            if asset.get("abi") == wanted:
                return asset
    return None


def fetch_nagisumi(pins, abi, dry_run):
    cfg = pins["nagisumi"]
    tag = cfg["tag"]
    print(f"Nagisumi suite {tag} ({abi})")
    catalog_data = download(release_url(cfg["repo"], tag, "catalog.json"))
    actual = sha256_hex(catalog_data)
    if actual != cfg["catalog_sha256"]:
        raise FetchError(
            f"catalog.json SHA-256 mismatch: expected {cfg['catalog_sha256']}, got {actual}. "
            "The pin and the release disagree; update pins.json deliberately, not silently."
        )
    print(f"  ok catalog.json sha256={actual[:16]}...")
    catalog = json.loads(catalog_data)

    home = pick_asset(
        [{"abi": k, **v} for k, v in cfg["home_assets"].items()], abi
    )
    if home is None:
        raise FetchError(f"no Nagisumi Home asset for abi {abi}")
    accept(
        "NagisumiHome.apk",
        download(release_url(cfg["repo"], tag, home["file"])),
        home["sha256"],
        dry_run,
    )

    for app in catalog["apps"]:
        app_id = app["id"]
        if app_id not in APP_FILES:
            print(f"  skip {app_id}: not a ROM prebuilt module")
            continue
        asset = pick_asset(app["assets"], abi)
        if asset is None:
            raise FetchError(f"no asset for {app_id} with abi {abi}")
        data = download(release_url(cfg["repo"], tag, asset["file"]))
        if len(data) != asset["sizeBytes"]:
            raise FetchError(
                f"size mismatch for {asset['file']}: catalog says {asset['sizeBytes']}, "
                f"downloaded {len(data)}"
            )
        accept(APP_FILES[app_id], data, asset["sha256"], dry_run)


def fetch_termux(pins, abi, dry_run):
    cfg = pins["termux"]
    print(f"Termux {cfg['tag']} ({abi})")
    assets = cfg["assets"]
    key = abi if abi in assets else "universal"
    asset = assets[key]
    accept(
        "Termux.apk",
        download(release_url(cfg["repo"], cfg["tag"], asset["file"])),
        asset["sha256"],
        dry_run,
    )


def fetch_kakehashi(pins, skip):
    cfg = pins["kakehashi"]
    print("Kakehashi")
    if cfg.get("release"):
        raise FetchError("kakehashi release pin present but fetch is not implemented yet")
    msg = (
        "  no release APK exists for HomeLabGate/kakehashi (checked when pins.json was written).\n"
        "  Build it from source and place the signed APK at vendor/nagisumi/prebuilt/Kakehashi.apk:\n"
        "    git clone https://github.com/HomeLabGate/kakehashi\n"
        "    cd kakehashi && ./gradlew assembleRelease   # sign with the family key\n"
        "  Then record its SHA-256 in pins.json in the same commit that adds the release."
    )
    if skip:
        print(msg)
        print("  (--skip-kakehashi: continuing without it; the image build will fail until it exists)")
        return
    raise FetchError(msg + "\n  Re-run with --skip-kakehashi to fetch the other prebuilts.")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--abi", default="arm64-v8a",
                        choices=["arm64-v8a", "armeabi-v7a", "x86_64", "universal"])
    parser.add_argument("--dry-run", action="store_true",
                        help="download and verify, write nothing")
    parser.add_argument("--skip-kakehashi", action="store_true")
    args = parser.parse_args(argv)

    with open(PINS_PATH) as f:
        pins = json.load(f)

    try:
        fetch_nagisumi(pins, args.abi, args.dry_run)
        fetch_termux(pins, args.abi, args.dry_run)
        fetch_kakehashi(pins, args.skip_kakehashi)
    except FetchError as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    except Exception as e:  # network, JSON, IO: fail loudly, keep nothing partial
        print(f"error: fetch failed: {e}", file=sys.stderr)
        return 1

    if ABI_WARNINGS:
        print("\na64 readiness warnings (these APKs cannot run native code on a64 devices):")
        for warning in ABI_WARNINGS:
            print(f"  - {warning}")
    print("All prebuilts fetched and verified." if not args.dry_run
          else "Dry run complete: every download verified, nothing written.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
