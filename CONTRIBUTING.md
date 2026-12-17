# Contributing to Nagisumi ROM

Thanks for helping. This project is young: the baseline is code and build
definitions, and the most valuable contributions right now are device
bring-up reports, build fixes, and tests.

## Ground rules

- Read `AGENTS.md` first — Ponytail discipline and the safety rules are
  not optional.
- One logical change per commit or pull request. Keep diffs reviewable.
- Tests: stateful or security-relevant logic (state machines, config
  validation, hash verification, atomic writes) needs unit tests that fail
  without the fix.
- Run before pushing:

  ```sh
  python3 scripts/check.py
  cd rust && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
  ```

## Device reports

Use the intake form in `docs/DEVICE-BRINGUP.md`. Exact model, Android
version it launched with, Treble/VNDK properties, and a stock restore path
are required before anyone attempts a boot. "It didn't work" without those
details cannot be acted on.

## What not to do

- Do not commit APKs, keys, or device serials.
- Do not add privileged permissions without a feature justification.
- Do not claim device support that has not booted. The supported-device
  list is earned one device at a time.

## License

By contributing you agree your work is licensed GPL-3.0-or-later, matching
the project.
