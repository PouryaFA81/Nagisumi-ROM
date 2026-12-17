# Terminal defaults

Termux is the ROM's terminal engine (see `docs/TERMINAL-LINUX.md`).
These files ship in the image at `/system/etc/nagisumi/terminal/`
and are copied to `~/.termux/` on first boot by the setup flow.
They are defaults, not locks: users edit their copies freely, and
`nagisumi.toml` (`[terminal]`) controls the ROM-level switches
(enabled, font size, extra keys).
