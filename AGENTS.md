# AGENTS.md — working rules for Nagisumi ROM

## 1. Ponytail discipline (v5)

Before writing code, stop at the first rung that fully works:

1. Does this need to exist at all? If not, skip it and say so.
2. Is it already in this codebase or in a family repo? Reuse it.
3. Does the standard library / platform do it? Use that.
4. Does an already-accepted dependency solve it? Use that.
5. Can it be one clear line? Write that line.
6. Only then write the minimum code that works, with a test when the
   logic is non-trivial.

Never cut, to save lines: validation at trust boundaries, error handling,
security checks, accessibility, or tests for stateful/security-relevant
logic. End every work report with what was skipped or not checked.

## 2. Repo rules

- SPDX header (`SPDX-License-Identifier: GPL-3.0-or-later`) on every new
  source file. GPL-3.0-or-later throughout; see `NOTICE` for included work.
- Small, logical commits. Each commit should leave `scripts/check.py` and
  `cargo test` green.
- No secrets, tokens, signing keys, or personal device identifiers in the
  repo, ever. Prebuilt APKs are fetched and hash-verified at build time,
  never committed.
- Privileged permissions are deliberate: every entry in
  `vendor/nagisumi/permissions/` needs a comment naming the feature that
  requires it. A missing allowlist entry stops Android 9+ devices booting;
  an unjustified one is a security bug.
- Rust core crates stay std-only so they remain AOSP-in-tree friendly.
  A new dependency needs a written reason in the commit message.
- Honest status: docs and commit messages say what was actually verified
  (unit tests, CI, emulator, device) and what was not. "It builds" is not
  "it boots"; "it boots on the emulator" is not "it works on your phone".

## 3. Safety rules

- Never flash, unlock, root, or wipe a device from automation. Device work
  is owner-driven, on a spare test phone, after `docs/DEVICE-BRINGUP.md`.
- Hash verification failures are refusals, not warnings. A prebuilt that
  does not match its pinned SHA-256 does not enter an image.
- Kakehashi's boundary holds inside the ROM: provider keys never leave
  Kakehashi, external callers get status/chat/rewrite only, cloud rewrite
  stays opt-in.
