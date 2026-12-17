// SPDX-License-Identifier: GPL-3.0-or-later
//! Core logic for the `nagisumi` command: argument parsing and
//! atomic, idempotent config edits. Kept separate from `main`
//! so every behaviour here is unit-tested without a terminal.

use nagisumi_config::{validate_theme_name, write_atomic, Config, ConfigError};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Status,
    ConfigValidate {
        path: Option<PathBuf>,
    },
    ConfigShow {
        path: Option<PathBuf>,
    },
    ThemeList,
    ThemeSet {
        name: String,
        config: Option<PathBuf>,
    },
    LinuxStatus,
    LinuxPlan,
    Version,
    Help,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CliError(pub String);

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for CliError {}

pub const USAGE: &str = "\
nagisumi — the Nagisumi ROM command

USAGE:
  nagisumi status
  nagisumi config validate [PATH]
  nagisumi config show [PATH]
  nagisumi theme list
  nagisumi theme set <name> [--config PATH]
  nagisumi linux status
  nagisumi linux plan
  nagisumi version

The config defaults to /data/nagisumi/nagisumi.toml; set
NAGISUMI_CONFIG to override. `linux plan` is a dry run: it
prints the exact argv vectors and changes nothing.";

pub fn parse_args(args: &[String]) -> Result<Command, CliError> {
    let err = |msg: &str| CliError(format!("{msg}\n\n{USAGE}"));
    let first = args.first().map(|s| s.as_str());
    match first {
        None | Some("help") | Some("--help") | Some("-h") => Ok(Command::Help),
        Some("version") | Some("--version") => Ok(Command::Version),
        Some("status") => Ok(Command::Status),
        Some("config") => match args.get(1).map(|s| s.as_str()) {
            Some("validate") => Ok(Command::ConfigValidate {
                path: args.get(2).map(PathBuf::from),
            }),
            Some("show") => Ok(Command::ConfigShow {
                path: args.get(2).map(PathBuf::from),
            }),
            _ => Err(err("expected `nagisumi config validate|show [PATH]`")),
        },
        Some("theme") => match args.get(1).map(|s| s.as_str()) {
            Some("list") => Ok(Command::ThemeList),
            Some("set") => {
                let name = args
                    .get(2)
                    .cloned()
                    .ok_or_else(|| err("`theme set` needs a theme name"))?;
                let mut config = None;
                let mut i = 3;
                while i < args.len() {
                    if args[i] == "--config" {
                        config = Some(PathBuf::from(
                            args.get(i + 1)
                                .ok_or_else(|| err("--config needs a path"))?,
                        ));
                        i += 2;
                    } else {
                        return Err(err(&format!("unknown argument `{}`", args[i])));
                    }
                }
                Ok(Command::ThemeSet { name, config })
            }
            _ => Err(err("expected `nagisumi theme list|set <name>`")),
        },
        Some("linux") => match args.get(1).map(|s| s.as_str()) {
            Some("status") => Ok(Command::LinuxStatus),
            Some("plan") => Ok(Command::LinuxPlan),
            _ => Err(err("expected `nagisumi linux status|plan`")),
        },
        Some(other) => Err(err(&format!("unknown command `{other}`"))),
    }
}

pub fn default_config_path() -> PathBuf {
    std::env::var_os("NAGISUMI_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/data/nagisumi/nagisumi.toml"))
}

/// Set `[theme] name` in a config file, atomically and
/// idempotently: setting the theme that is already set leaves
/// the file byte-identical, and every other line — comments
/// included — is preserved. The result is validated before it
/// is written, so this can never produce an invalid config.
pub fn set_theme(config_path: &Path, name: &str) -> Result<Config, CliError> {
    validate_theme_name(name).map_err(|e: ConfigError| CliError(e.to_string()))?;
    let text = fs::read_to_string(config_path)
        .map_err(|e| CliError(format!("cannot read {}: {e}", config_path.display())))?;
    let updated = set_theme_in_text(&text, name)?;
    let cfg = Config::parse_and_validate(&updated)
        .map_err(|e| CliError(format!("refusing to write invalid config: {e}")))?;
    if updated != text {
        write_atomic(config_path, &updated)
            .map_err(|e| CliError(format!("cannot write {}: {e}", config_path.display())))?;
    }
    Ok(cfg)
}

/// Pure text transform behind [`set_theme`]: replace the
/// `name = ...` line inside `[theme]`, or insert it when the
/// section or key is absent.
pub fn set_theme_in_text(text: &str, name: &str) -> Result<String, CliError> {
    validate_theme_name(name).map_err(|e: ConfigError| CliError(e.to_string()))?;
    let replacement = format!("name = \"{name}\"");
    let mut out: Vec<String> = Vec::new();
    let mut in_theme = false;
    let mut theme_seen = false;
    let mut replaced = false;
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_theme && !replaced {
                out.push(replacement.clone());
                replaced = true;
            }
            in_theme = trimmed == "[theme]";
            if in_theme {
                theme_seen = true;
            }
            out.push(raw.to_string());
            continue;
        }
        if in_theme && !replaced {
            if let Some((key, _)) = trimmed.split_once('=') {
                if key.trim() == "name" {
                    out.push(replacement.clone());
                    replaced = true;
                    continue;
                }
            }
        }
        out.push(raw.to_string());
    }
    if in_theme && !replaced {
        out.push(replacement.clone());
    }
    if !theme_seen {
        if !out.is_empty() && !out.last().unwrap().is_empty() {
            out.push(String::new());
        }
        out.push("[theme]".to_string());
        out.push(replacement);
    }
    let mut result = out.join("\n");
    result.push('\n');
    Ok(result)
}

/// Built-in themes shipped with the ROM, plus any `*.toml` in
/// the themes directory. Names are validated before listing so
/// a stray file can never advertise an unusable theme.
pub fn list_themes(themes_dir: &Path) -> Vec<String> {
    let mut names = vec!["ink".to_string()];
    if let Ok(entries) = fs::read_dir(themes_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map(|e| e == "toml").unwrap_or(false) {
                if let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) {
                    if validate_theme_name(&stem).is_ok() && !names.contains(&stem) {
                        names.push(stem);
                    }
                }
            }
        }
    }
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_all_commands() {
        assert_eq!(parse_args(&args(&[])).unwrap(), Command::Help);
        assert_eq!(parse_args(&args(&["status"])).unwrap(), Command::Status);
        assert_eq!(
            parse_args(&args(&["config", "validate"])).unwrap(),
            Command::ConfigValidate { path: None }
        );
        assert_eq!(
            parse_args(&args(&["config", "show", "/tmp/x.toml"])).unwrap(),
            Command::ConfigShow {
                path: Some(PathBuf::from("/tmp/x.toml"))
            }
        );
        assert_eq!(
            parse_args(&args(&["theme", "set", "paper"])).unwrap(),
            Command::ThemeSet {
                name: "paper".into(),
                config: None
            }
        );
        assert_eq!(
            parse_args(&args(&["theme", "set", "paper", "--config", "/tmp/c.toml"])).unwrap(),
            Command::ThemeSet {
                name: "paper".into(),
                config: Some(PathBuf::from("/tmp/c.toml"))
            }
        );
        assert_eq!(
            parse_args(&args(&["linux", "plan"])).unwrap(),
            Command::LinuxPlan
        );
        assert!(parse_args(&args(&["bogus"])).is_err());
        assert!(parse_args(&args(&["theme", "set"])).is_err());
        assert!(parse_args(&args(&["config"])).is_err());
    }

    #[test]
    fn theme_set_replaces_only_the_theme_name() {
        let text = "# my config\n[theme]\nname = \"ink\"\naccent = \"#FF8800\"\n\n[system]\nname = \"Nagisumi\"\n";
        let out = set_theme_in_text(text, "paper").unwrap();
        assert!(out.contains("name = \"paper\""));
        assert!(out.contains("accent = \"#FF8800\""));
        assert!(out.contains("# my config"));
        // [system] name untouched.
        assert!(out.contains("[system]\nname = \"Nagisumi\""));
        let cfg = Config::parse_and_validate(&out).unwrap();
        assert_eq!(cfg.theme_name, "paper");
        assert_eq!(cfg.system_name, "Nagisumi");
    }

    #[test]
    fn theme_set_inserts_missing_section_and_key() {
        let out = set_theme_in_text("[system]\nchannel = \"beta\"\n", "paper").unwrap();
        let cfg = Config::parse_and_validate(&out).unwrap();
        assert_eq!(cfg.theme_name, "paper");
        assert_eq!(cfg.channel, "beta");

        let out = set_theme_in_text(
            "[theme]\naccent = \"#FF8800\"\n[ota]\nenabled = true\n",
            "paper",
        )
        .unwrap();
        let cfg = Config::parse_and_validate(&out).unwrap();
        assert_eq!(cfg.theme_name, "paper");
        assert_eq!(cfg.theme_accent, "#FF8800");
    }

    #[test]
    fn theme_set_is_idempotent_and_atomic_on_disk() {
        let dir = std::env::temp_dir().join(format!("nagisumi-cli-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("nagisumi.toml");
        fs::write(&path, "[theme]\nname = \"ink\"\n").unwrap();
        set_theme(&path, "paper").unwrap();
        let once = fs::read_to_string(&path).unwrap();
        set_theme(&path, "paper").unwrap();
        let twice = fs::read_to_string(&path).unwrap();
        assert_eq!(once, twice, "setting the same theme twice changed the file");
        // Traversal names refused, file untouched.
        assert!(set_theme(&path, "../evil").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), once);
        // No temp files left behind.
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn theme_set_refuses_to_write_over_invalid_config() {
        let dir = std::env::temp_dir().join(format!("nagisumi-cli-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("nagisumi.toml");
        let bad = "[theme]\nname = \"ink\"\nsparkle = true\n";
        fs::write(&path, bad).unwrap();
        assert!(set_theme(&path, "paper").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), bad);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_themes_includes_builtin_and_valid_files_only() {
        let dir = std::env::temp_dir().join(format!("nagisumi-cli-themes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("paper.toml"), "[theme]\n").unwrap();
        fs::write(dir.join("Bad Name.toml"), "[theme]\n").unwrap();
        fs::write(dir.join("notes.txt"), "hi").unwrap();
        assert_eq!(
            list_themes(&dir),
            vec!["ink".to_string(), "paper".to_string()]
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
