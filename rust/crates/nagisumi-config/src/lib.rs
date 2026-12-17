// SPDX-License-Identifier: GPL-3.0-or-later
//! Declarative configuration for Nagisumi ROM.
//!
//! The configuration grammar is a small, strict subset of TOML:
//! sections (`[theme]`), `key = value` pairs, string / boolean /
//! integer / string-array values, and `#` comments. Unknown keys,
//! duplicate keys and out-of-range values are rejected with
//! line-numbered errors, because this file is the contract between
//! the user, `nagisumid`, and the `nagisumi` CLI: silently ignoring
//! a typo would apply a different system than the one declared.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// A parsed configuration value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(String),
    Bool(bool),
    Int(i64),
    StrArray(Vec<String>),
}

impl Value {
    fn kind(&self) -> &'static str {
        match self {
            Value::Str(_) => "string",
            Value::Bool(_) => "boolean",
            Value::Int(_) => "integer",
            Value::StrArray(_) => "string array",
        }
    }
}

/// One validation or parse failure. `line` is 1-based; 0 means the
/// failure concerns the file as a whole.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigError {
    pub line: usize,
    pub message: String,
}

impl ConfigError {
    fn at(line: usize, message: impl Into<String>) -> Self {
        ConfigError {
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            write!(f, "config: {}", self.message)
        } else {
            write!(f, "config line {}: {}", self.line, self.message)
        }
    }
}

impl std::error::Error for ConfigError {}

/// Raw parsed document: section -> key -> (value, line).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Document {
    pub sections: BTreeMap<String, BTreeMap<String, (Value, usize)>>,
}

fn strip_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' if in_string => escaped = true,
            '"' => in_string = !in_string,
            '#' if !in_string => return &line[..i],
            _ => {}
        }
    }
    line
}

fn parse_string(raw: &str, line: usize) -> Result<String, ConfigError> {
    let inner = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or_else(|| ConfigError::at(line, format!("expected a quoted string, got `{raw}`")))?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => {
                    return Err(ConfigError::at(
                        line,
                        format!("unsupported escape `\\{other}` in string"),
                    ))
                }
                None => return Err(ConfigError::at(line, "unterminated escape in string")),
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

fn parse_value(raw: &str, line: usize) -> Result<Value, ConfigError> {
    let raw = raw.trim();
    if raw.starts_with('"') {
        return Ok(Value::Str(parse_string(raw, line)?));
    }
    if raw == "true" {
        return Ok(Value::Bool(true));
    }
    if raw == "false" {
        return Ok(Value::Bool(false));
    }
    if let Some(inner) = raw.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        let mut items = Vec::new();
        let inner = inner.trim();
        if !inner.is_empty() {
            for part in split_array(inner, line)? {
                items.push(parse_string(part.trim(), line)?);
            }
        }
        return Ok(Value::StrArray(items));
    }
    if let Ok(n) = raw.parse::<i64>() {
        return Ok(Value::Int(n));
    }
    Err(ConfigError::at(
        line,
        format!("unrecognised value `{raw}` (expected string, boolean, integer, or string array)"),
    ))
}

fn split_array(inner: &str, line: usize) -> Result<Vec<String>, ConfigError> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut escaped = false;
    for c in inner.chars() {
        if escaped {
            current.push(c);
            escaped = false;
            continue;
        }
        match c {
            '\\' if in_string => {
                current.push(c);
                escaped = true;
            }
            '"' => {
                current.push(c);
                in_string = !in_string;
            }
            ',' if !in_string => {
                parts.push(std::mem::take(&mut current));
            }
            _ => current.push(c),
        }
    }
    if in_string {
        return Err(ConfigError::at(line, "unterminated string in array"));
    }
    parts.push(current);
    Ok(parts)
}

fn is_valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// Parse the configuration grammar. This checks syntax only; use
/// [`Config::from_document`] for schema validation.
pub fn parse(text: &str) -> Result<Document, ConfigError> {
    let mut doc = Document::default();
    let mut current: Option<String> = None;
    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let name = rest
                .strip_suffix(']')
                .ok_or_else(|| ConfigError::at(line_no, "section header must end with `]`"))?
                .trim();
            if !is_valid_name(name) {
                return Err(ConfigError::at(
                    line_no,
                    format!("invalid section name `{name}`"),
                ));
            }
            if doc.sections.contains_key(name) {
                return Err(ConfigError::at(
                    line_no,
                    format!("duplicate section [{name}]"),
                ));
            }
            doc.sections.insert(name.to_string(), BTreeMap::new());
            current = Some(name.to_string());
            continue;
        }
        let section = current.as_ref().ok_or_else(|| {
            ConfigError::at(line_no, "key/value pair before any [section] header")
        })?;
        let (key, value_raw) = line
            .split_once('=')
            .ok_or_else(|| ConfigError::at(line_no, "expected `key = value`"))?;
        let key = key.trim();
        if !is_valid_name(key) {
            return Err(ConfigError::at(line_no, format!("invalid key `{key}`")));
        }
        let value = parse_value(value_raw, line_no)?;
        let entries = doc
            .sections
            .get_mut(section)
            .expect("current section was just inserted or seen");
        if entries.contains_key(key) {
            return Err(ConfigError::at(
                line_no,
                format!("duplicate key `{key}` in [{section}]"),
            ));
        }
        entries.insert(key.to_string(), (value, line_no));
    }
    Ok(doc)
}

/// The validated system configuration. Every field has an omakase
/// default: a fresh install works with an empty file, and each key
/// the user sets overrides exactly one decision.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub system_name: String,
    pub channel: String,
    pub first_boot_wizard: bool,
    pub theme_name: String,
    pub theme_accent: String,
    pub wallpaper: String,
    pub ai_enabled: bool,
    pub ai_provider: String,
    pub ai_cloud_rewrite: bool,
    pub ai_on_device_voice: bool,
    pub terminal_enabled: bool,
    pub terminal_font_size: i64,
    pub terminal_extra_keys: bool,
    pub linux_enabled: bool,
    pub linux_distro: String,
    pub linux_rootfs: String,
    pub linux_autostart: bool,
    pub default_home: String,
    pub default_browser: String,
    pub default_sms: String,
    pub default_dialer: String,
    pub ota_enabled: bool,
    pub ota_check_interval_hours: i64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            system_name: "Nagisumi".to_string(),
            channel: "stable".to_string(),
            first_boot_wizard: true,
            theme_name: "ink".to_string(),
            theme_accent: "#E8E6DF".to_string(),
            wallpaper: "stillwater".to_string(),
            ai_enabled: true,
            ai_provider: "kakehashi".to_string(),
            ai_cloud_rewrite: false,
            ai_on_device_voice: true,
            terminal_enabled: true,
            terminal_font_size: 14,
            terminal_extra_keys: true,
            linux_enabled: true,
            linux_distro: "arch".to_string(),
            linux_rootfs: "/data/nagisumi/linux/arch".to_string(),
            linux_autostart: false,
            default_home: "app.nagisumi.home".to_string(),
            default_browser: "app.nagisumi.web".to_string(),
            default_sms: "app.nagisumi.messages".to_string(),
            default_dialer: "app.nagisumi.phone".to_string(),
            ota_enabled: true,
            ota_check_interval_hours: 24,
        }
    }
}

const SCHEMA: &[(&str, &[&str])] = &[
    ("system", &["name", "channel", "first_boot_wizard"]),
    ("theme", &["name", "accent", "wallpaper"]),
    (
        "ai",
        &["enabled", "provider", "cloud_rewrite", "on_device_voice"],
    ),
    ("terminal", &["enabled", "font_size", "extra_keys"]),
    ("linux", &["enabled", "distro", "rootfs", "autostart"]),
    (
        "apps",
        &[
            "default_home",
            "default_browser",
            "default_sms",
            "default_dialer",
        ],
    ),
    ("ota", &["enabled", "check_interval_hours"]),
];

fn get<'a>(doc: &'a Document, section: &str, key: &str) -> Option<&'a (Value, usize)> {
    doc.sections.get(section).and_then(|s| s.get(key))
}

fn as_str(doc: &Document, section: &str, key: &str, out: &mut String) -> Result<(), ConfigError> {
    if let Some((value, line)) = get(doc, section, key) {
        match value {
            Value::Str(s) => *out = s.clone(),
            other => {
                return Err(ConfigError::at(
                    *line,
                    format!("[{section}] {key} must be a string, got {}", other.kind()),
                ))
            }
        }
    }
    Ok(())
}

fn as_bool(doc: &Document, section: &str, key: &str, out: &mut bool) -> Result<(), ConfigError> {
    if let Some((value, line)) = get(doc, section, key) {
        match value {
            Value::Bool(b) => *out = *b,
            other => {
                return Err(ConfigError::at(
                    *line,
                    format!("[{section}] {key} must be a boolean, got {}", other.kind()),
                ))
            }
        }
    }
    Ok(())
}

fn as_int(doc: &Document, section: &str, key: &str, out: &mut i64) -> Result<(), ConfigError> {
    if let Some((value, line)) = get(doc, section, key) {
        match value {
            Value::Int(n) => *out = *n,
            other => {
                return Err(ConfigError::at(
                    *line,
                    format!("[{section}] {key} must be an integer, got {}", other.kind()),
                ))
            }
        }
    }
    Ok(())
}

/// A theme name is a single path component: lowercase, digits,
/// `-` and `_`. Anything else (including `..`, `/`, `\`) is
/// rejected so a theme name can never escape the themes directory.
pub fn validate_theme_name(name: &str) -> Result<(), ConfigError> {
    if name.is_empty() || name.len() > 64 {
        return Err(ConfigError::at(0, "theme name must be 1-64 characters"));
    }
    if !is_valid_name(name) || name.starts_with('-') {
        return Err(ConfigError::at(
            0,
            format!("invalid theme name `{name}` (lowercase letters, digits, `-`, `_` only)"),
        ));
    }
    Ok(())
}

fn validate_package_name(
    value: &str,
    section: &str,
    key: &str,
    line: usize,
) -> Result<(), ConfigError> {
    let ok = value.contains('.')
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
        && !value.starts_with('.')
        && !value.ends_with('.');
    if !ok {
        return Err(ConfigError::at(
            line,
            format!("[{section}] {key} `{value}` is not a valid package name"),
        ));
    }
    Ok(())
}

fn validate_accent(value: &str, line: usize) -> Result<(), ConfigError> {
    let hex = value.strip_prefix('#').unwrap_or("");
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(ConfigError::at(
            line,
            format!("[theme] accent `{value}` must be a #RRGGBB colour"),
        ));
    }
    Ok(())
}

/// Validate a guest rootfs path: absolute, under the Nagisumi data
/// directory, and free of `..` components. Shared with
/// `nagisumi-linux` so config and runtime enforce the same rule.
pub fn validate_rootfs_path(path: &str) -> Result<PathBuf, ConfigError> {
    let p = Path::new(path);
    if !p.is_absolute() {
        return Err(ConfigError::at(
            0,
            format!("rootfs path `{path}` must be absolute"),
        ));
    }
    if !path.starts_with("/data/nagisumi/linux/") {
        return Err(ConfigError::at(
            0,
            format!("rootfs path `{path}` must live under /data/nagisumi/linux/"),
        ));
    }
    for component in p.components() {
        if component.as_os_str() == ".." {
            return Err(ConfigError::at(
                0,
                format!("rootfs path `{path}` must not contain `..`"),
            ));
        }
    }
    Ok(p.to_path_buf())
}

impl Config {
    /// Validate a parsed document against the schema. Unknown
    /// sections and keys are errors, not warnings.
    pub fn from_document(doc: &Document) -> Result<Config, ConfigError> {
        for (section, entries) in &doc.sections {
            let known = SCHEMA
                .iter()
                .find(|(name, _)| name == section)
                .ok_or_else(|| {
                    let line = entries.values().next().map(|(_, l)| *l).unwrap_or(0);
                    ConfigError::at(line, format!("unknown section [{section}]"))
                })?;
            for (key, (_, line)) in entries {
                if !known.1.contains(&key.as_str()) {
                    return Err(ConfigError::at(
                        *line,
                        format!("unknown key `{key}` in [{section}]"),
                    ));
                }
            }
        }

        let mut cfg = Config::default();
        as_str(doc, "system", "name", &mut cfg.system_name)?;
        as_str(doc, "system", "channel", &mut cfg.channel)?;
        as_bool(
            doc,
            "system",
            "first_boot_wizard",
            &mut cfg.first_boot_wizard,
        )?;
        as_str(doc, "theme", "name", &mut cfg.theme_name)?;
        as_str(doc, "theme", "accent", &mut cfg.theme_accent)?;
        as_str(doc, "theme", "wallpaper", &mut cfg.wallpaper)?;
        as_bool(doc, "ai", "enabled", &mut cfg.ai_enabled)?;
        as_str(doc, "ai", "provider", &mut cfg.ai_provider)?;
        as_bool(doc, "ai", "cloud_rewrite", &mut cfg.ai_cloud_rewrite)?;
        as_bool(doc, "ai", "on_device_voice", &mut cfg.ai_on_device_voice)?;
        as_bool(doc, "terminal", "enabled", &mut cfg.terminal_enabled)?;
        as_int(doc, "terminal", "font_size", &mut cfg.terminal_font_size)?;
        as_bool(doc, "terminal", "extra_keys", &mut cfg.terminal_extra_keys)?;
        as_bool(doc, "linux", "enabled", &mut cfg.linux_enabled)?;
        as_str(doc, "linux", "distro", &mut cfg.linux_distro)?;
        as_str(doc, "linux", "rootfs", &mut cfg.linux_rootfs)?;
        as_bool(doc, "linux", "autostart", &mut cfg.linux_autostart)?;
        as_str(doc, "apps", "default_home", &mut cfg.default_home)?;
        as_str(doc, "apps", "default_browser", &mut cfg.default_browser)?;
        as_str(doc, "apps", "default_sms", &mut cfg.default_sms)?;
        as_str(doc, "apps", "default_dialer", &mut cfg.default_dialer)?;
        as_bool(doc, "ota", "enabled", &mut cfg.ota_enabled)?;
        as_int(
            doc,
            "ota",
            "check_interval_hours",
            &mut cfg.ota_check_interval_hours,
        )?;

        cfg.validate(doc)?;
        Ok(cfg)
    }

    fn line_of(doc: &Document, section: &str, key: &str) -> usize {
        get(doc, section, key).map(|(_, l)| *l).unwrap_or(0)
    }

    fn validate(&self, doc: &Document) -> Result<(), ConfigError> {
        if !matches!(self.channel.as_str(), "stable" | "beta" | "dev") {
            return Err(ConfigError::at(
                Self::line_of(doc, "system", "channel"),
                format!(
                    "[system] channel `{}` must be stable, beta, or dev",
                    self.channel
                ),
            ));
        }
        validate_theme_name(&self.theme_name).map_err(|mut e| {
            e.line = Self::line_of(doc, "theme", "name");
            e
        })?;
        validate_accent(&self.theme_accent, Self::line_of(doc, "theme", "accent"))?;
        if !is_valid_name(&self.wallpaper) {
            return Err(ConfigError::at(
                Self::line_of(doc, "theme", "wallpaper"),
                format!(
                    "[theme] wallpaper `{}` must be a wallpaper id",
                    self.wallpaper
                ),
            ));
        }
        if !matches!(self.ai_provider.as_str(), "kakehashi" | "none") {
            return Err(ConfigError::at(
                Self::line_of(doc, "ai", "provider"),
                format!(
                    "[ai] provider `{}` must be kakehashi or none",
                    self.ai_provider
                ),
            ));
        }
        if self.ai_cloud_rewrite && !self.ai_enabled {
            return Err(ConfigError::at(
                Self::line_of(doc, "ai", "cloud_rewrite"),
                "[ai] cloud_rewrite requires ai.enabled = true",
            ));
        }
        if !(8..=32).contains(&self.terminal_font_size) {
            return Err(ConfigError::at(
                Self::line_of(doc, "terminal", "font_size"),
                format!(
                    "[terminal] font_size {} is outside 8-32",
                    self.terminal_font_size
                ),
            ));
        }
        if self.linux_distro != "arch" {
            return Err(ConfigError::at(
                Self::line_of(doc, "linux", "distro"),
                format!(
                    "[linux] distro `{}` is not supported yet (only `arch`)",
                    self.linux_distro
                ),
            ));
        }
        validate_rootfs_path(&self.linux_rootfs).map_err(|mut e| {
            e.line = Self::line_of(doc, "linux", "rootfs");
            e
        })?;
        for (key, value) in [
            ("default_home", &self.default_home),
            ("default_browser", &self.default_browser),
            ("default_sms", &self.default_sms),
            ("default_dialer", &self.default_dialer),
        ] {
            validate_package_name(value, "apps", key, Self::line_of(doc, "apps", key))?;
        }
        if !(1..=168).contains(&self.ota_check_interval_hours) {
            return Err(ConfigError::at(
                Self::line_of(doc, "ota", "check_interval_hours"),
                format!(
                    "[ota] check_interval_hours {} is outside 1-168",
                    self.ota_check_interval_hours
                ),
            ));
        }
        Ok(())
    }

    /// Parse and validate configuration text in one step.
    pub fn parse_and_validate(text: &str) -> Result<Config, ConfigError> {
        let doc = parse(text)?;
        Config::from_document(&doc)
    }

    /// Serialise back to the configuration grammar. Round-trips
    /// through [`Config::parse_and_validate`].
    pub fn to_text(&self) -> String {
        format!(
            "# Nagisumi ROM configuration. Managed by `nagisumi config` and nagisumid.\n\
             [system]\nname = \"{}\"\nchannel = \"{}\"\nfirst_boot_wizard = {}\n\n\
             [theme]\nname = \"{}\"\naccent = \"{}\"\nwallpaper = \"{}\"\n\n\
             [ai]\nenabled = {}\nprovider = \"{}\"\ncloud_rewrite = {}\non_device_voice = {}\n\n\
             [terminal]\nenabled = {}\nfont_size = {}\nextra_keys = {}\n\n\
             [linux]\nenabled = {}\ndistro = \"{}\"\nrootfs = \"{}\"\nautostart = {}\n\n\
             [apps]\ndefault_home = \"{}\"\ndefault_browser = \"{}\"\ndefault_sms = \"{}\"\ndefault_dialer = \"{}\"\n\n\
             [ota]\nenabled = {}\ncheck_interval_hours = {}\n",
            self.system_name,
            self.channel,
            self.first_boot_wizard,
            self.theme_name,
            self.theme_accent,
            self.wallpaper,
            self.ai_enabled,
            self.ai_provider,
            self.ai_cloud_rewrite,
            self.ai_on_device_voice,
            self.terminal_enabled,
            self.terminal_font_size,
            self.terminal_extra_keys,
            self.linux_enabled,
            self.linux_distro,
            self.linux_rootfs,
            self.linux_autostart,
            self.default_home,
            self.default_browser,
            self.default_sms,
            self.default_dialer,
            self.ota_enabled,
            self.ota_check_interval_hours,
        )
    }
}

/// A resolved theme: the colours the shell paints with.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub name: String,
    pub background: String,
    pub surface: String,
    pub text: String,
    pub accent: String,
}

impl Theme {
    /// The built-in Ink theme: true black, warm paper text.
    pub fn ink() -> Theme {
        Theme {
            name: "ink".to_string(),
            background: "#000000".to_string(),
            surface: "#0B0B0C".to_string(),
            text: "#E8E6DF".to_string(),
            accent: "#E8E6DF".to_string(),
        }
    }

    /// Parse a theme file: a `[theme]` section with `background`,
    /// `surface`, `text`, and `accent` colours. Missing colours
    /// fall back to Ink values so a partial theme still renders.
    pub fn from_text(name: &str, text: &str) -> Result<Theme, ConfigError> {
        validate_theme_name(name)?;
        let doc = parse(text)?;
        let mut theme = Theme::ink();
        theme.name = name.to_string();
        for (key, slot) in [
            ("background", &mut theme.background),
            ("surface", &mut theme.surface),
            ("text", &mut theme.text),
            ("accent", &mut theme.accent),
        ] {
            if let Some((value, line)) = get(&doc, "theme", key) {
                match value {
                    Value::Str(s) => {
                        validate_accent(s, *line)?;
                        *slot = s.clone();
                    }
                    other => {
                        return Err(ConfigError::at(
                            *line,
                            format!(
                                "[theme] {key} must be a colour string, got {}",
                                other.kind()
                            ),
                        ))
                    }
                }
            }
        }
        Ok(theme)
    }
}

/// Resolve the active theme from the themes directory. A missing
/// or unreadable theme file falls back to built-in Ink rather
/// than failing the boot: a broken theme must never brick the
/// shell. A theme file that exists but is invalid also falls
/// back, and the error is returned alongside for logging.
pub fn resolve_theme(themes_dir: &Path, name: &str) -> (Theme, Option<ConfigError>) {
    if let Err(e) = validate_theme_name(name) {
        return (Theme::ink(), Some(e));
    }
    let path = themes_dir.join(format!("{name}.toml"));
    match fs::read_to_string(&path) {
        Ok(text) => match Theme::from_text(name, &text) {
            Ok(theme) => (theme, None),
            Err(e) => (Theme::ink(), Some(e)),
        },
        Err(_) => (Theme::ink(), None),
    }
}

/// Write `contents` to `path` atomically: write a temp file in
/// the same directory, fsync it, rename over the target, then
/// fsync the directory. A crash or power loss mid-write leaves
/// either the old file or the new file, never a torn one.
pub fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let tmp = dir.join(format!(".{file_name}.tmp-{}", std::process::id()));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(contents.as_bytes())?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    if let Ok(dir_file) = fs::File::open(dir) {
        let _ = dir_file.sync_all();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r##"
# a comment
[system]
channel = "beta"

[theme]
name = "ink"
accent = "#FF8800"

[terminal]
font_size = 16

[apps]
default_home = "app.nagisumi.home"
"##;

    #[test]
    fn valid_config_parses_and_defaults_fill_the_rest() {
        let cfg = Config::parse_and_validate(VALID).unwrap();
        assert_eq!(cfg.channel, "beta");
        assert_eq!(cfg.theme_accent, "#FF8800");
        assert_eq!(cfg.terminal_font_size, 16);
        assert_eq!(cfg.ai_provider, "kakehashi");
        assert!(!cfg.ai_cloud_rewrite);
    }

    #[test]
    fn empty_config_is_the_omakase_default() {
        let cfg = Config::parse_and_validate("").unwrap();
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn unknown_key_is_rejected_with_line_number() {
        let err =
            Config::parse_and_validate("[theme]\nname = \"ink\"\nsparkle = true\n").unwrap_err();
        assert_eq!(err.line, 3);
        assert!(err.message.contains("unknown key `sparkle`"));
    }

    #[test]
    fn unknown_section_is_rejected() {
        let err = Config::parse_and_validate("[crypto]\nmining = true\n").unwrap_err();
        assert!(err.message.contains("unknown section [crypto]"));
    }

    #[test]
    fn duplicate_key_is_rejected() {
        let err =
            Config::parse_and_validate("[theme]\nname = \"ink\"\nname = \"paper\"\n").unwrap_err();
        assert_eq!(err.line, 3);
        assert!(err.message.contains("duplicate key"));
    }

    #[test]
    fn wrong_type_is_rejected() {
        let err = Config::parse_and_validate("[terminal]\nfont_size = \"big\"\n").unwrap_err();
        assert!(err.message.contains("must be an integer"));
    }

    #[test]
    fn theme_name_traversal_is_rejected() {
        for bad in ["../etc", "..", "a/b", "a\\b", "/abs", "Ink", "-ink", ""] {
            assert!(
                validate_theme_name(bad).is_err(),
                "expected {bad:?} rejected"
            );
        }
        assert!(validate_theme_name("ink").is_ok());
        assert!(validate_theme_name("paper-2_dark").is_ok());
        let err = Config::parse_and_validate("[theme]\nname = \"../evil\"\n").unwrap_err();
        assert!(err.message.contains("invalid theme name"));
    }

    #[test]
    fn rootfs_path_rules_are_enforced() {
        assert!(validate_rootfs_path("/data/nagisumi/linux/arch").is_ok());
        assert!(validate_rootfs_path("relative/arch").is_err());
        assert!(validate_rootfs_path("/data/other/arch").is_err());
        assert!(validate_rootfs_path("/data/nagisumi/linux/../evil").is_err());
        assert!(validate_rootfs_path("/data/nagisumi/linux").is_err());
    }

    #[test]
    fn out_of_range_values_are_rejected() {
        assert!(Config::parse_and_validate("[terminal]\nfont_size = 4\n").is_err());
        assert!(Config::parse_and_validate("[terminal]\nfont_size = 99\n").is_err());
        assert!(Config::parse_and_validate("[ota]\ncheck_interval_hours = 0\n").is_err());
        assert!(Config::parse_and_validate("[system]\nchannel = \"nightly\"\n").is_err());
        assert!(Config::parse_and_validate("[theme]\naccent = \"red\"\n").is_err());
        assert!(
            Config::parse_and_validate("[ai]\nenabled = false\ncloud_rewrite = true\n").is_err()
        );
    }

    #[test]
    fn syntax_errors_are_line_numbered() {
        let err = Config::parse_and_validate("[theme]\nname \"ink\"\n").unwrap_err();
        assert_eq!(err.line, 2);
        let err = Config::parse_and_validate("name = \"ink\"\n").unwrap_err();
        assert_eq!(err.line, 1);
    }

    #[test]
    fn serialisation_round_trips() {
        let cfg = Config::parse_and_validate(VALID).unwrap();
        let again = Config::parse_and_validate(&cfg.to_text()).unwrap();
        assert_eq!(cfg, again);
    }

    #[test]
    fn string_escapes_and_arrays_parse() {
        let doc = parse("[system]\nname = \"a \\\"quoted\\\" name\"\n").unwrap();
        let (v, _) = get(&doc, "system", "name").unwrap();
        assert_eq!(*v, Value::Str("a \"quoted\" name".to_string()));
        let doc = parse("[x]\nlist = [\"a\", \"b,c\", \"d\"]\n").unwrap();
        let (v, _) = get(&doc, "x", "list").unwrap();
        assert_eq!(
            *v,
            Value::StrArray(vec!["a".into(), "b,c".into(), "d".into()])
        );
    }

    #[test]
    fn theme_resolution_falls_back_to_ink() {
        let dir = std::env::temp_dir().join(format!("nagisumi-theme-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        // Missing file -> Ink, no error.
        let (theme, err) = resolve_theme(&dir, "ink");
        assert_eq!(theme, Theme::ink());
        assert!(err.is_none());
        // Invalid file -> Ink, error reported.
        fs::write(dir.join("broken.toml"), "[theme]\nbackground = \"red\"\n").unwrap();
        let (theme, err) = resolve_theme(&dir, "broken");
        assert_eq!(theme.background, "#000000");
        assert!(err.is_some());
        // Valid partial theme -> overrides applied, rest from Ink.
        fs::write(
            dir.join("paper.toml"),
            "[theme]\nbackground = \"#F5F0E6\"\n",
        )
        .unwrap();
        let (theme, err) = resolve_theme(&dir, "paper");
        assert_eq!(theme.background, "#F5F0E6");
        assert_eq!(theme.text, "#E8E6DF");
        assert!(err.is_none());
        // Traversal name -> Ink, error reported.
        let (_, err) = resolve_theme(&dir, "../evil");
        assert!(err.is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("nagisumi-atomic-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.txt");
        write_atomic(&path, "first").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "first");
        write_atomic(&path, "second").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "temp files left behind: {leftovers:?}"
        );
        // A stale temp from a crashed write must not affect readers.
        fs::write(dir.join(".state.txt.tmp-999"), "torn").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        write_atomic(&path, "third").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "third");
        let _ = fs::remove_dir_all(&dir);
    }
}
