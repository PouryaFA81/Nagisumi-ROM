// SPDX-License-Identifier: GPL-3.0-or-later
//! nagisumid core: OTA state machine and durable daemon state.
//!
//! The daemon's one inviolable rule: state on disk is always
//! either the previous valid state or the next valid state.
//! Writes go through [`nagisumi_config::write_atomic`], and a
//! corrupt state file recovers to a safe `Idle` with the error
//! surfaced — never to a half-applied update.

use nagisumi_config::write_atomic;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// Where an over-the-air update stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtaState {
    Idle,
    Checking,
    Downloading,
    Verifying,
    Ready,
    Failed,
}

impl OtaState {
    pub fn as_str(&self) -> &'static str {
        match self {
            OtaState::Idle => "idle",
            OtaState::Checking => "checking",
            OtaState::Downloading => "downloading",
            OtaState::Verifying => "verifying",
            OtaState::Ready => "ready",
            OtaState::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Option<OtaState> {
        match s {
            "idle" => Some(OtaState::Idle),
            "checking" => Some(OtaState::Checking),
            "downloading" => Some(OtaState::Downloading),
            "verifying" => Some(OtaState::Verifying),
            "ready" => Some(OtaState::Ready),
            "failed" => Some(OtaState::Failed),
            _ => None,
        }
    }
}

/// Events driving the OTA lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtaEvent {
    StartCheck,
    UpdateFound,
    NoUpdate,
    DownloadComplete,
    VerifyOk,
    VerifyFailed,
    Error,
    Applied,
    Reset,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OtaTransitionError {
    pub from: OtaState,
    pub event: OtaEvent,
}

impl fmt::Display for OtaTransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ota: event {:?} is not valid in state {}",
            self.event,
            self.from.as_str()
        )
    }
}

impl std::error::Error for OtaTransitionError {}

/// Apply one OTA event. Verification failure and any mid-flight
/// error land in `Failed`; `Failed` returns to `Idle` only via
/// `Reset`, so a failed update is a deliberate, visible state —
/// the daemon never loops retrying a bad payload on its own.
pub fn transition(state: OtaState, event: OtaEvent) -> Result<OtaState, OtaTransitionError> {
    use OtaEvent::*;
    use OtaState::*;
    let next = match (state, event) {
        (Idle, StartCheck) => Checking,
        (Checking, UpdateFound) => Downloading,
        (Checking, NoUpdate) => Idle,
        (Checking, Error) => Failed,
        (Downloading, DownloadComplete) => Verifying,
        (Downloading, Error) => Failed,
        (Verifying, VerifyOk) => Ready,
        (Verifying, VerifyFailed) => Failed,
        (Verifying, Error) => Failed,
        (Ready, Applied) => Idle,
        (Ready, Reset) => Idle,
        (Failed, Reset) => Idle,
        _ => return Err(OtaTransitionError { from: state, event }),
    };
    Ok(next)
}

/// Durable daemon state, stored as `key = value` lines so it can
/// be inspected with `cat` on a broken device.
#[derive(Debug, Clone, PartialEq)]
pub struct DaemonState {
    pub ota: OtaState,
    pub applied_theme: String,
    pub config_hash: String,
    pub last_error: String,
}

impl Default for DaemonState {
    fn default() -> Self {
        DaemonState {
            ota: OtaState::Idle,
            applied_theme: "ink".to_string(),
            config_hash: String::new(),
            last_error: String::new(),
        }
    }
}

impl DaemonState {
    pub fn to_text(&self) -> String {
        format!(
            "ota = {}\napplied_theme = {}\nconfig_hash = {}\nlast_error = {}\n",
            self.ota.as_str(),
            self.applied_theme,
            self.config_hash,
            self.last_error.replace('\n', " "),
        )
    }

    /// Parse state text. Unknown keys are ignored (forward
    /// compatibility), but an unrecognised OTA state is an error:
    /// guessing at update state is how devices brick.
    pub fn from_text(text: &str) -> Result<DaemonState, String> {
        let mut state = DaemonState::default();
        for (idx, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| format!("state line {}: expected `key = value`", idx + 1))?;
            match key.trim() {
                "ota" => {
                    state.ota = OtaState::parse(value.trim()).ok_or_else(|| {
                        format!(
                            "state line {}: unknown ota state `{}`",
                            idx + 1,
                            value.trim()
                        )
                    })?;
                }
                "applied_theme" => state.applied_theme = value.trim().to_string(),
                "config_hash" => state.config_hash = value.trim().to_string(),
                "last_error" => state.last_error = value.trim().to_string(),
                _ => {}
            }
        }
        Ok(state)
    }

    pub fn apply(&mut self, event: OtaEvent) -> Result<OtaState, OtaTransitionError> {
        self.ota = transition(self.ota, event)?;
        if self.ota != OtaState::Failed {
            self.last_error.clear();
        }
        Ok(self.ota)
    }

    pub fn fail(&mut self, message: impl Into<String>) {
        self.last_error = message.into();
        // Best effort: record the failure in the state machine
        // too, when the current state has an Error edge.
        if let Ok(next) = transition(self.ota, OtaEvent::Error) {
            self.ota = next;
        }
    }
}

/// File-backed state store with atomic saves and safe recovery.
#[derive(Debug, Clone)]
pub struct StateStore {
    path: PathBuf,
}

impl StateStore {
    pub fn new(path: impl Into<PathBuf>) -> StateStore {
        StateStore { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Load state. A missing file yields defaults. A corrupt
    /// file yields defaults plus the error, and the corrupt file
    /// is left in place for inspection — recovery must not
    /// destroy evidence.
    pub fn load(&self) -> (DaemonState, Option<String>) {
        match fs::read_to_string(&self.path) {
            Ok(text) => match DaemonState::from_text(&text) {
                Ok(state) => (state, None),
                Err(e) => (DaemonState::default(), Some(e)),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (DaemonState::default(), None),
            Err(e) => (DaemonState::default(), Some(e.to_string())),
        }
    }

    pub fn save(&self, state: &DaemonState) -> std::io::Result<()> {
        write_atomic(&self.path, &state.to_text())
    }
}

/// Seed the live config from the system defaults on first boot.
///
/// The image ships `/system/etc/nagisumi/nagisumi.toml` as the
/// read-only default; the daemon works on the `/data` copy so
/// user edits survive OTA. When the live config is missing and
/// a seed exists, copy it (atomically) and report `true`. An
/// existing live config is never overwritten, and a missing
/// seed is not an error — the caller reports the unreadable
/// config as before.
pub fn seed_config_if_missing(config_path: &Path, seed_path: &Path) -> std::io::Result<bool> {
    if config_path.exists() {
        return Ok(false);
    }
    let text = match fs::read_to_string(seed_path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    write_atomic(config_path, &text)?;
    Ok(true)
}

/// A tiny FNV-1a hash, used only to detect config changes
/// between daemon polls. Not a security hash — integrity uses
/// SHA-256 via the platform tool.
pub fn config_fingerprint(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ota_happy_path() {
        let mut s = DaemonState::default();
        assert_eq!(s.apply(OtaEvent::StartCheck).unwrap(), OtaState::Checking);
        assert_eq!(
            s.apply(OtaEvent::UpdateFound).unwrap(),
            OtaState::Downloading
        );
        assert_eq!(
            s.apply(OtaEvent::DownloadComplete).unwrap(),
            OtaState::Verifying
        );
        assert_eq!(s.apply(OtaEvent::VerifyOk).unwrap(), OtaState::Ready);
        assert_eq!(s.apply(OtaEvent::Applied).unwrap(), OtaState::Idle);
    }

    #[test]
    fn ota_no_update_returns_to_idle() {
        let mut s = DaemonState::default();
        s.apply(OtaEvent::StartCheck).unwrap();
        assert_eq!(s.apply(OtaEvent::NoUpdate).unwrap(), OtaState::Idle);
    }

    #[test]
    fn verify_failure_lands_in_failed_and_needs_reset() {
        let mut s = DaemonState::default();
        s.apply(OtaEvent::StartCheck).unwrap();
        s.apply(OtaEvent::UpdateFound).unwrap();
        s.apply(OtaEvent::DownloadComplete).unwrap();
        assert_eq!(s.apply(OtaEvent::VerifyFailed).unwrap(), OtaState::Failed);
        // No silent retry loop: StartCheck from Failed is invalid.
        assert!(s.apply(OtaEvent::StartCheck).is_err());
        assert_eq!(s.apply(OtaEvent::Reset).unwrap(), OtaState::Idle);
        assert_eq!(s.apply(OtaEvent::StartCheck).unwrap(), OtaState::Checking);
    }

    #[test]
    fn invalid_ota_transitions_are_rejected() {
        assert!(transition(OtaState::Idle, OtaEvent::VerifyOk).is_err());
        assert!(transition(OtaState::Ready, OtaEvent::StartCheck).is_err());
        assert!(transition(OtaState::Downloading, OtaEvent::Applied).is_err());
    }

    #[test]
    fn fail_records_error_and_state() {
        let mut s = DaemonState::default();
        s.apply(OtaEvent::StartCheck).unwrap();
        s.fail("network unreachable");
        assert_eq!(s.ota, OtaState::Failed);
        assert_eq!(s.last_error, "network unreachable");
        s.apply(OtaEvent::Reset).unwrap();
        assert_eq!(s.last_error, "");
    }

    #[test]
    fn state_text_round_trips() {
        let mut s = DaemonState::default();
        s.apply(OtaEvent::StartCheck).unwrap();
        s.applied_theme = "paper".to_string();
        s.config_hash = config_fingerprint("x");
        let again = DaemonState::from_text(&s.to_text()).unwrap();
        assert_eq!(s, again);
    }

    #[test]
    fn corrupt_state_recovers_to_idle_with_error() {
        let dir = std::env::temp_dir().join(format!("nagisumid-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let store = StateStore::new(dir.join("state.txt"));
        // Missing file -> defaults, no error.
        let (state, err) = store.load();
        assert_eq!(state, DaemonState::default());
        assert!(err.is_none());
        // Save + reload.
        let mut s = DaemonState::default();
        s.apply(OtaEvent::StartCheck).unwrap();
        store.save(&s).unwrap();
        let (loaded, err) = store.load();
        assert_eq!(loaded.ota, OtaState::Checking);
        assert!(err.is_none());
        // Corrupt OTA state -> defaults + error, file preserved.
        fs::write(store.path(), "ota = exploding\n").unwrap();
        let (recovered, err) = store.load();
        assert_eq!(recovered.ota, OtaState::Idle);
        assert!(err.is_some());
        assert_eq!(
            fs::read_to_string(store.path()).unwrap(),
            "ota = exploding\n"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn seed_config_copies_once_and_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("nagisumid-seed-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let seed = dir.join("seed.toml");
        let live = dir.join("data/nagisumi.toml");
        // No seed -> no copy, no error.
        assert!(!seed_config_if_missing(&live, &seed).unwrap());
        assert!(!live.exists());
        // Seed present -> copied, parent dirs created.
        fs::write(&seed, "seeded\n").unwrap();
        assert!(seed_config_if_missing(&live, &seed).unwrap());
        assert_eq!(fs::read_to_string(&live).unwrap(), "seeded\n");
        // Existing live config is never overwritten.
        fs::write(&live, "user edit\n").unwrap();
        assert!(!seed_config_if_missing(&live, &seed).unwrap());
        assert_eq!(fs::read_to_string(&live).unwrap(), "user edit\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fingerprint_detects_changes() {
        assert_eq!(config_fingerprint("a"), config_fingerprint("a"));
        assert_ne!(config_fingerprint("a"), config_fingerprint("b"));
    }
}
