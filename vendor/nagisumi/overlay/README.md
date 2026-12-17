# Resource overlays

Runtime resource overlays (RROs) for the Nagisumi system image,
one directory per target package, each with its own `Android.bp`
(`runtime_resource_overlay`) and `res/values/` overrides.

- `framework/` — `NagisumiFrameworkOverlay` targeting `android`:
  night mode by default, round icons, navigation bar shown.
  Deliberately minimal: only framework values that are stable
  across AOSP versions.

Planned, added only with the feature that needs them (and listed
in `../nagisumi.mk` at the same time):

- SystemUI — quick settings and lock screen in the glass style.
- Settings — matching theme and a Nagisumi entry point.
- Role/default-app configuration for HOME, browser, SMS, dialer
  (the config defaults already name the packages; the role
  overlay lands with first-boot work in Phase 4).
