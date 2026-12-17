# Prebuilt APKs

The APK files in this directory are fetched, never committed. Run
`scripts/fetch-prebuilts.py` from the repo root: it downloads the
Nagisumi suite from its pinned release (verifying `catalog.json`
against `pins.json`, then every APK against the catalog), Termux
from its pinned release, and reports Kakehashi's status. Any
SHA-256 mismatch aborts the fetch and leaves no partial file
behind.

Module-to-file mapping lives in `Android.bp`; the fetch script
renames downloads to the names declared there.
