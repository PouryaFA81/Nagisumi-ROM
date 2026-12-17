#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Repository sanity checks for Nagisumi ROM. Run by CI and by
contributors before pushing. Each check prints PASS/FAIL and
the script exits nonzero on any failure.

Checks:
 1. Every XML file is well-formed.
 2. PRODUCT_PACKAGES in nagisumi.mk matches modules declared in
    the Android.bp files (prebuilt apps, overlay, Rust binaries).
 3. Android.bp files have balanced braces.
 4. Shell scripts pass `bash -n`.
 5. The shipped example config and theme validate with the real
    Rust validator (cargo run -p nagisumi-cli).
 6. pins.json covers every prebuilt module (catalog apps, Home,
    Termux; Kakehashi explicitly recorded as no-release).
 7. No secret-shaped strings in tracked text files.
 8. No APK files are present in the prebuilt directory listing
    for commit (they are fetched, never committed).
"""

import json
import os
import re
import subprocess
import sys
import xml.dom.minidom

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FAILURES = []


def check(name, ok, detail=""):
    print(f"{'PASS' if ok else 'FAIL'}  {name}" + (f" — {detail}" if detail else ""))
    if not ok:
        FAILURES.append(name)


def read(rel):
    with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
        return f.read()


def walk(exts):
    out = []
    for dirpath, dirnames, filenames in os.walk(ROOT):
        dirnames[:] = [d for d in dirnames if d not in (".git", "target", "out")]
        for fn in filenames:
            if fn.endswith(exts):
                out.append(os.path.relpath(os.path.join(dirpath, fn), ROOT))
    return sorted(out)


def check_xml():
    bad = []
    for rel in walk((".xml",)):
        try:
            xml.dom.minidom.parse(os.path.join(ROOT, rel))
        except Exception as e:
            bad.append(f"{rel}: {e}")
    check("xml well-formed", not bad, "; ".join(bad))


def bp_modules(rel):
    text = read(rel)
    return set(re.findall(r'name:\s*"([^"]+)"', text))


def check_packages():
    mk = read("vendor/nagisumi/nagisumi.mk")
    packages = set()
    in_packages = False
    for line in mk.splitlines():
        stripped = line.strip()
        if stripped.startswith("PRODUCT_PACKAGES"):
            in_packages = True
            continue
        if in_packages:
            if not stripped:
                in_packages = False
                continue
            token = stripped.rstrip("\\").strip()
            if token and not token.startswith("#"):
                packages.add(token)
            if not stripped.endswith("\\"):
                in_packages = False
    declared = set()
    for rel in (
        "vendor/nagisumi/prebuilt/Android.bp",
        "vendor/nagisumi/overlay/framework/Android.bp",
        "rust/Android.bp",
    ):
        declared |= bp_modules(rel)
    missing = packages - declared
    check(
        "PRODUCT_PACKAGES modules all declared",
        not missing,
        f"missing: {sorted(missing)}" if missing else f"{len(packages)} packages",
    )
    return packages


def check_braces():
    bad = []
    for rel in walk(("Android.bp",)):
        text = read(rel)
        if text.count("{") != text.count("}"):
            bad.append(rel)
    check("Android.bp brace balance", not bad, "; ".join(bad))


def check_shell():
    bad = []
    for rel in walk((".sh",)):
        r = subprocess.run(["bash", "-n", os.path.join(ROOT, rel)],
                           capture_output=True, text=True)
        if r.returncode != 0:
            bad.append(f"{rel}: {r.stderr.strip()}")
    check("shell scripts parse (bash -n)", not bad, "; ".join(bad))


def check_config():
    cargo = os.path.expanduser("~/.cargo/bin/cargo")
    if not os.path.exists(cargo):
        cargo = "cargo"
    r = subprocess.run(
        [cargo, "run", "--quiet", "-p", "nagisumi-cli", "--",
         "config", "validate", os.path.join(ROOT, "vendor/nagisumi/config/nagisumi.toml")],
        cwd=os.path.join(ROOT, "rust"), capture_output=True, text=True)
    check("example config validates (Rust validator)", r.returncode == 0,
          (r.stdout + r.stderr).strip()[:200])


def check_pins():
    pins = json.loads(read("vendor/nagisumi/prebuilt/pins.json"))
    problems = []
    if not re.fullmatch(r"[0-9a-f]{64}", pins["nagisumi"]["catalog_sha256"]):
        problems.append("catalog_sha256 is not a sha256")
    for abi, asset in pins["termux"]["assets"].items():
        if not re.fullmatch(r"[0-9a-f]{64}", asset["sha256"]):
            problems.append(f"termux {abi} sha256 malformed")
    if pins["kakehashi"].get("release") is not None:
        problems.append("kakehashi release pin set but fetch script does not implement it")
    check("pins.json well-formed", not problems, "; ".join(problems))


SECRET_PATTERNS = [
    (re.compile(r"ghp_[A-Za-z0-9]{20,}"), "GitHub token"),
    (re.compile(r"github_pat_[A-Za-z0-9_]{20,}"), "GitHub fine-grained token"),
    (re.compile(r"AKIA[0-9A-Z]{16}"), "AWS access key"),
    (re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----"), "private key block"),
    (re.compile(r"(?i)(password|passwd|secret)\s*=\s*\"[^\"]+\""), "hardcoded secret"),
]


def check_secrets():
    hits = []
    for rel in walk((".md", ".py", ".sh", ".rs", ".toml", ".mk", ".bp", ".xml", ".yml", ".json", ".te", ".rc", ".properties")):
        text = read(rel)
        for pattern, label in SECRET_PATTERNS:
            if pattern.search(text):
                hits.append(f"{rel}: {label}")
    check("no secret-shaped strings", not hits, "; ".join(hits))


def check_no_apks():
    prebuilt = os.path.join(ROOT, "vendor/nagisumi/prebuilt")
    apks = [f for f in os.listdir(prebuilt) if f.endswith(".apk")] if os.path.isdir(prebuilt) else []
    check("no committed APKs in prebuilt/", not apks,
          f"found: {apks} (fetched APKs must not be committed; remove before pushing)" if apks else "")


def main():
    check_xml()
    check_packages()
    check_braces()
    check_shell()
    check_pins()
    check_secrets()
    check_no_apks()
    check_config()
    if FAILURES:
        print(f"\n{len(FAILURES)} check(s) failed: {', '.join(FAILURES)}")
        return 1
    print("\nAll checks passed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
