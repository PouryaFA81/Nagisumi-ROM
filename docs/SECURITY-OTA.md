# Security, signing, and OTA

Owning a system image means owning its security maintenance. This
document is the contract: how Nagisumi ROM is signed, patched, and
updated — and the honest limits users must know before installing it.

## Signing keys

- ROM release keys are separate from the app signing key. They are
  generated offline, stored offline (hardware token or encrypted offline
  backup), and never committed to any repository or CI secret store that
  builds untrusted code.
- Key custody is a named-person decision made before the first public
  release: who holds the keys, who is the backup holder, and what happens
  if a key is lost (answer: installed devices are stranded on their last
  signed build, which is why the backup exists).
- Losing or leaking a release key is a stop-the-line event: releases halt,
  users are told plainly, and a new key means a new install lineage.

## Security patches

- Cadence: monthly, tracking AOSP security bulletins on the base branch.
  Each release states its Android security patch level and the vendor
  patch level it inherits from the device base.
- A ROM that lags patches is worse than stock. If patching stalls, the
  project says so in the release notes and tells users to stop using
  stale builds. Silence is not an option.
- GSI honesty: the vendor partition (HALs, kernel, firmware) is patched
  only by the device maker. A GSI on an abandoned vendor base inherits
  that base's unpatched flaws; per-device notes record the vendor patch
  level so users can judge.

## OTA design (Phase 6, designed now, built then)

- Signed OTA packages, verified twice: package signature by recovery /
  update engine, payload hashes before application. A hash mismatch is a
  refusal, matching the prebuilt-fetch discipline in this repo.
- A/B devices update to the inactive slot; the previous slot remains the
  fallback until the new slot boots successfully.
- The daemon state machine (`idle → checking → downloading → verifying →
  ready → applied`, `failed` requiring explicit reset) is already
  implemented and tested in `nagisumid`; the transport (HTTPS fetch,
  delta generation, hosting) lands with Phase 6 and gets its own review.
- Rollback protection: updates do not downgrade the security patch level
  silently; a deliberate downgrade is a manual, wiped reinstall.

## Privileged permissions

- The launcher is the only Nagisumi priv-app. Its allowlist
  (`vendor/nagisumi/permissions/`) carries exactly three permissions,
  each commented with its feature: silent suite install, silent suite
  removal, and double-tap-to-lock via the power manager.
- Kakehashi and Termux are regular system apps, not priv-apps. AI keys
  and terminal access do not need privileged permissions, so they do
  not get them.
- Every future allowlist entry needs the same treatment: feature first,
  permission second, comment always. On Android 9+ a missing entry stops
  the boot; an unjustified entry is a standing security bug.

## Play Integrity and banking apps — the honest paragraph

A custom-signed ROM on an unlocked bootloader will fail strong Play
Integrity checks, and some banking, payment, and DRM-protected apps will
refuse to run. This is not a bug we can patch away honestly; spoofing
attestation is an arms race this project will not enter. Users who depend
on those apps should keep a stock device for them. The ROM's job is to be
a good, well-maintained system for the apps that accept it — and to say
this plainly before install, not after.

## Prebuilt supply chain

- Suite and terminal APKs are fetched at build time from their release
  pages and verified against SHA-256 pins in
  `vendor/nagisumi/prebuilt/pins.json` (see `scripts/fetch-prebuilts.py`).
  A mismatch aborts the fetch. APKs are never committed.
- Pins are updated deliberately, in their own commit, with the release
  they came from named in the message.
