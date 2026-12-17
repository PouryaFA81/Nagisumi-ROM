// SPDX-License-Identifier: GPL-3.0-or-later
//! `nagisumi`: the one command for the ROM — status, config,
//! themes, and the Linux guest, in the Omarchy spirit.

use nagisumi_cli::{default_config_path, list_themes, parse_args, set_theme, Command, USAGE};
use nagisumi_config::Config;
use nagisumi_linux::{plan_install, plan_shell, Guest, GuestState};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn load_config(path: &Path) -> Result<Config, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Config::parse_and_validate(&text).map_err(|e| e.to_string())
}

fn themes_dir() -> PathBuf {
    std::env::var_os("NAGISUMI_THEMES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/data/nagisumi/themes"))
}

fn guest_state(cfg: &Config) -> GuestState {
    // Baseline: guest state is derived from the rootfs on disk.
    // nagisumid owns the durable state file from Phase 4 on.
    let rootfs = Path::new(&cfg.linux_rootfs);
    if rootfs.join("usr/bin/bash").exists() {
        GuestState::Ready
    } else if rootfs.exists() {
        GuestState::Failed
    } else {
        GuestState::Absent
    }
}

fn run(cmd: Command) -> Result<String, String> {
    match cmd {
        Command::Help => Ok(USAGE.to_string()),
        Command::Version => Ok(format!("nagisumi {}", env!("CARGO_PKG_VERSION"))),
        Command::Status => {
            let path = default_config_path();
            let cfg = load_config(&path)?;
            let guest = guest_state(&cfg);
            Ok(format!(
                "system: {} ({})\ntheme: {} (accent {})\nai: {}\nterminal: {}\nlinux: {} ({}, {})\nota: {}",
                cfg.system_name,
                cfg.channel,
                cfg.theme_name,
                cfg.theme_accent,
                if cfg.ai_enabled {
                    cfg.ai_provider.as_str()
                } else {
                    "off"
                },
                if cfg.terminal_enabled { "on" } else { "off" },
                if cfg.linux_enabled { &cfg.linux_distro } else { "off" },
                guest.as_str(),
                cfg.linux_rootfs,
                if cfg.ota_enabled { "on" } else { "off" },
            ))
        }
        Command::ConfigValidate { path } => {
            let path = path.unwrap_or_else(default_config_path);
            load_config(&path)?;
            Ok(format!("{}: valid", path.display()))
        }
        Command::ConfigShow { path } => {
            let path = path.unwrap_or_else(default_config_path);
            Ok(load_config(&path)?.to_text())
        }
        Command::ThemeList => {
            let path = default_config_path();
            let active = load_config(&path).map(|c| c.theme_name).unwrap_or_default();
            let mut out = String::new();
            for name in list_themes(&themes_dir()) {
                out.push_str(if name == active { "* " } else { "  " });
                out.push_str(&name);
                out.push('\n');
            }
            Ok(out.trim_end().to_string())
        }
        Command::ThemeSet { name, config } => {
            let path = config.unwrap_or_else(default_config_path);
            let cfg = set_theme(&path, &name).map_err(|e| e.to_string())?;
            Ok(format!("theme set to {}", cfg.theme_name))
        }
        Command::LinuxStatus => {
            let cfg = load_config(&default_config_path())?;
            let guest = Guest::new(&cfg.linux_rootfs).map_err(|e| e.to_string())?;
            Ok(format!(
                "linux guest: {} (distro={}, rootfs={}, state={})",
                if cfg.linux_enabled {
                    "enabled"
                } else {
                    "disabled"
                },
                cfg.linux_distro,
                guest.rootfs.display(),
                guest_state(&cfg).as_str(),
            ))
        }
        Command::LinuxPlan => {
            let cfg = load_config(&default_config_path())?;
            let rootfs = Path::new(&cfg.linux_rootfs);
            let tarball = rootfs.with_extension("tar.gz");
            // Display quoting only: execution always uses the
            // argv vectors themselves, never this string.
            let show = |cmd: &[String]| {
                cmd.iter()
                    .map(|a| {
                        if a.chars()
                            .any(|c| c.is_whitespace() || ";|&$`\"'".contains(c))
                        {
                            format!("{a:?}")
                        } else {
                            a.clone()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let mut out = String::from("dry run — nothing will be executed\n\ninstall:\n");
            for cmd in plan_install(rootfs, &tarball) {
                out.push_str(&format!("  {}\n", show(&cmd)));
            }
            out.push_str(&format!(
                "  (stdin for sha256sum: {})\n",
                nagisumi_linux::install_checksum_line(&tarball, "<sha256-from-release-manifest>")
            ));
            out.push_str("\nshell:\n");
            out.push_str(&format!("  {}\n", show(&plan_shell(rootfs))));
            out.push_str(
                "\nnote: the guest is a proot userland — no root, no GPU acceleration, no systemd.",
            );
            Ok(out)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_args(&args) {
        Ok(cmd) => match run(cmd) {
            Ok(out) => {
                println!("{out}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("nagisumi: {e}");
                ExitCode::from(1)
            }
        },
        Err(e) => {
            eprintln!("nagisumi: {e}");
            ExitCode::from(2)
        }
    }
}
