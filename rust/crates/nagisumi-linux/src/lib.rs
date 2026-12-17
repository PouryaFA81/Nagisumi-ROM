// SPDX-License-Identifier: GPL-3.0-or-later
//! Arch Linux ARM guest lifecycle for Nagisumi ROM.
//!
//! The guest is a proot userland: no root, no kernel changes, and
//! honest limits (no GPU acceleration, no systemd). This crate
//! owns the two things that must never be improvised at runtime:
//! the guest state machine and the command planner. The planner
//! returns argv vectors only — never shell strings — so a path or
//! argument can never become shell syntax.

use nagisumi_config::validate_rootfs_path;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Lifecycle of the Linux guest rootfs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuestState {
    Absent,
    Installing,
    Ready,
    Running,
    Stopped,
    Failed,
}

impl GuestState {
    pub fn as_str(&self) -> &'static str {
        match self {
            GuestState::Absent => "absent",
            GuestState::Installing => "installing",
            GuestState::Ready => "ready",
            GuestState::Running => "running",
            GuestState::Stopped => "stopped",
            GuestState::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Option<GuestState> {
        match s {
            "absent" => Some(GuestState::Absent),
            "installing" => Some(GuestState::Installing),
            "ready" => Some(GuestState::Ready),
            "running" => Some(GuestState::Running),
            "stopped" => Some(GuestState::Stopped),
            "failed" => Some(GuestState::Failed),
            _ => None,
        }
    }
}

/// Events that move the guest lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuestEvent {
    Install,
    InstallSucceeded,
    InstallFailed,
    Start,
    Stop,
    ProcessExited,
    Remove,
    Reset,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TransitionError {
    pub from: GuestState,
    pub event: GuestEvent,
}

impl fmt::Display for TransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "guest: event {:?} is not valid in state {}",
            self.event,
            self.from.as_str()
        )
    }
}

impl std::error::Error for TransitionError {}

/// Apply one event. Every failure path lands in `Failed` (never
/// a half-installed `Ready`), and `Failed` can only be left via
/// `Reset`, which requires the caller to clean the rootfs first —
/// a failed install is never silently retried over its own debris.
pub fn transition(state: GuestState, event: GuestEvent) -> Result<GuestState, TransitionError> {
    use GuestEvent::*;
    use GuestState::*;
    let next = match (state, event) {
        (Absent, Install) => Installing,
        (Installing, InstallSucceeded) => Ready,
        (Installing, InstallFailed) => Failed,
        (Ready, Start) => Running,
        (Stopped, Start) => Running,
        (Running, Stop) => Stopped,
        (Running, ProcessExited) => Stopped,
        (Ready, Remove) => Absent,
        (Stopped, Remove) => Absent,
        (Failed, Reset) => Absent,
        (Failed, Remove) => Absent,
        _ => return Err(TransitionError { from: state, event }),
    };
    Ok(next)
}

/// A validated guest rootfs location.
#[derive(Debug, Clone, PartialEq)]
pub struct Guest {
    pub rootfs: PathBuf,
    pub state: GuestState,
}

impl Guest {
    pub fn new(rootfs: &str) -> Result<Guest, nagisumi_config::ConfigError> {
        Ok(Guest {
            rootfs: validate_rootfs_path(rootfs)?,
            state: GuestState::Absent,
        })
    }

    pub fn apply(&mut self, event: GuestEvent) -> Result<GuestState, TransitionError> {
        self.state = transition(self.state, event)?;
        Ok(self.state)
    }
}

/// One planned command: an argv vector, executed directly.
pub type Argv = Vec<String>;

fn argv(parts: &[&str]) -> Argv {
    parts.iter().map(|s| s.to_string()).collect()
}

/// Plan a guest install: create the rootfs, verify the tarball
/// hash, then extract. Verification is its own step and runs
/// before extraction, so a corrupt or substituted tarball is
/// refused before any of its bytes land in the rootfs. The
/// `sha256sum -c -` step reads its checklist from stdin; the
/// runner feeds it [`install_checksum_line`] — data, not argv.
pub fn plan_install(rootfs: &Path, tarball: &Path) -> Vec<Argv> {
    let rootfs_s = rootfs.to_string_lossy().into_owned();
    let tarball_s = tarball.to_string_lossy().into_owned();
    vec![
        argv(&["mkdir", "-p", &rootfs_s]),
        argv(&["sha256sum", "-c", "-"]),
        argv(&["tar", "-xf", &tarball_s, "-C", &rootfs_s]),
    ]
}

/// The stdin checklist for the install plan's verification step,
/// in `sha256sum -c` format: `"<hash>  <path>"`.
pub fn install_checksum_line(tarball: &Path, expected_sha256: &str) -> String {
    format!("{}  {}", expected_sha256, tarball.to_string_lossy())
}

/// Plan a guest shell session under proot. Fake root (`-0`) is
/// userspace only: it changes what the guest believes, not what
/// Android permits, and this is documented to the user as such.
pub fn plan_shell(rootfs: &Path) -> Argv {
    let rootfs_s = rootfs.to_string_lossy().into_owned();
    argv(&[
        "proot",
        "-0",
        "-r",
        &rootfs_s,
        "-b",
        "/dev",
        "-b",
        "/proc",
        "-b",
        "/sys",
        "-b",
        "/data/nagisumi/linux/shared:/shared",
        "-w",
        "/root",
        "/usr/bin/env",
        "-i",
        "HOME=/root",
        "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
        "TERM=xterm-256color",
        "LANG=C.UTF-8",
        "/bin/bash",
        "--login",
    ])
}

/// Plan running one guest command (no login shell). The command
/// and its arguments stay separate argv elements end to end.
pub fn plan_run(rootfs: &Path, command: &[String]) -> Argv {
    let mut cmd = plan_shell(rootfs);
    // Replace the trailing login shell with the requested argv.
    cmd.truncate(cmd.len() - 2);
    cmd.extend(command.iter().cloned());
    cmd
}

#[derive(Debug, Clone, PartialEq)]
pub enum VerifyError {
    /// No sha256sum on this system (toybox provides it on Android).
    Unavailable,
    /// The file's hash does not match the expected value.
    Mismatch { expected: String, actual: String },
    /// The file could not be read or hashed.
    Io(String),
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VerifyError::Unavailable => {
                write!(
                    f,
                    "sha256sum is not available; refusing to proceed unverified"
                )
            }
            VerifyError::Mismatch { expected, actual } => {
                write!(f, "SHA-256 mismatch: expected {expected}, got {actual}")
            }
            VerifyError::Io(msg) => write!(f, "hash verification failed: {msg}"),
        }
    }
}

impl std::error::Error for VerifyError {}

/// Verify a file's SHA-256 using the platform `sha256sum`
/// (toybox on Android, coreutils on the host). When the tool is
/// missing this returns [`VerifyError::Unavailable`] — callers
/// must treat that as a refusal, never as a pass.
pub fn verify_sha256(path: &Path, expected: &str) -> Result<(), VerifyError> {
    let output = Command::new("sha256sum").arg(path).output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            VerifyError::Unavailable
        } else {
            VerifyError::Io(e.to_string())
        }
    })?;
    if !output.status.success() {
        return Err(VerifyError::Io(format!(
            "sha256sum exited with {}",
            output.status
        )));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let actual = stdout
        .split_whitespace()
        .next()
        .ok_or_else(|| VerifyError::Io("empty sha256sum output".to_string()))?
        .to_lowercase();
    if actual == expected.to_lowercase() {
        Ok(())
    } else {
        Err(VerifyError::Mismatch {
            expected: expected.to_lowercase(),
            actual,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn happy_path_lifecycle() {
        let mut g = Guest::new("/data/nagisumi/linux/arch").unwrap();
        assert_eq!(
            g.apply(GuestEvent::Install).unwrap(),
            GuestState::Installing
        );
        assert_eq!(
            g.apply(GuestEvent::InstallSucceeded).unwrap(),
            GuestState::Ready
        );
        assert_eq!(g.apply(GuestEvent::Start).unwrap(), GuestState::Running);
        assert_eq!(g.apply(GuestEvent::Stop).unwrap(), GuestState::Stopped);
        assert_eq!(g.apply(GuestEvent::Start).unwrap(), GuestState::Running);
        assert_eq!(
            g.apply(GuestEvent::ProcessExited).unwrap(),
            GuestState::Stopped
        );
        assert_eq!(g.apply(GuestEvent::Remove).unwrap(), GuestState::Absent);
    }

    #[test]
    fn failed_install_requires_reset_not_retry() {
        let mut g = Guest::new("/data/nagisumi/linux/arch").unwrap();
        g.apply(GuestEvent::Install).unwrap();
        assert_eq!(
            g.apply(GuestEvent::InstallFailed).unwrap(),
            GuestState::Failed
        );
        // No direct retry and no start from Failed.
        assert!(g.apply(GuestEvent::Install).is_err());
        assert!(g.apply(GuestEvent::Start).is_err());
        assert_eq!(g.apply(GuestEvent::Reset).unwrap(), GuestState::Absent);
        assert_eq!(
            g.apply(GuestEvent::Install).unwrap(),
            GuestState::Installing
        );
    }

    #[test]
    fn invalid_transitions_are_rejected() {
        assert!(transition(GuestState::Absent, GuestEvent::Start).is_err());
        assert!(transition(GuestState::Running, GuestEvent::Remove).is_err());
        assert!(transition(GuestState::Ready, GuestEvent::Install).is_err());
        assert!(transition(GuestState::Installing, GuestEvent::Start).is_err());
    }

    #[test]
    fn guest_rejects_bad_rootfs_paths() {
        assert!(Guest::new("/etc/arch").is_err());
        assert!(Guest::new("/data/nagisumi/linux/../evil").is_err());
        assert!(Guest::new("arch").is_err());
    }

    #[test]
    fn planner_never_builds_shell_strings() {
        // A path full of shell metacharacters must stay one argv
        // element; nothing in the plan may be a shell line.
        let rootfs = Path::new("/data/nagisumi/linux/arch; rm -rf /");
        let shell = plan_shell(rootfs);
        assert_eq!(shell[0], "proot");
        assert!(shell.contains(&"/data/nagisumi/linux/arch; rm -rf /".to_string()));
        assert!(!shell
            .iter()
            .any(|a| a == "sh" || a == "-c" || a == "bash" && shell[0] == "bash"));
        let run = plan_run(rootfs, &["pacman".to_string(), "-Syu; reboot".to_string()]);
        assert_eq!(run[run.len() - 2], "pacman");
        assert_eq!(run[run.len() - 1], "-Syu; reboot");
    }

    #[test]
    fn install_plan_verifies_before_extracting() {
        let tarball = Path::new("/data/nagisumi/linux/arch.tar.gz");
        let plan = plan_install(Path::new("/data/nagisumi/linux/arch"), tarball);
        assert_eq!(plan.len(), 3);
        assert_eq!(plan[0][0], "mkdir");
        assert_eq!(plan[1], argv(&["sha256sum", "-c", "-"]));
        assert_eq!(plan[2][0], "tar");
        // The expected hash travels as stdin data, never as argv.
        assert!(!plan.iter().flatten().any(|a| a.contains("abc123")));
        assert_eq!(
            install_checksum_line(tarball, "abc123"),
            "abc123  /data/nagisumi/linux/arch.tar.gz"
        );
    }

    #[test]
    fn sha256_verification_accepts_and_refuses() {
        let dir = std::env::temp_dir().join(format!("nagisumi-linux-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("payload.bin");
        fs::write(&file, b"abc").unwrap();
        // SHA-256("abc"), the FIPS 180-4 example digest.
        let good = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        match verify_sha256(&file, good) {
            Ok(()) => {}
            Err(VerifyError::Unavailable) => {
                // Host without sha256sum: refusal is the contract.
                return;
            }
            Err(e) => panic!("expected Ok, got {e}"),
        }
        let err = verify_sha256(&file, &"0".repeat(64)).unwrap_err();
        assert!(matches!(err, VerifyError::Mismatch { .. }));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn state_names_round_trip() {
        for s in [
            GuestState::Absent,
            GuestState::Installing,
            GuestState::Ready,
            GuestState::Running,
            GuestState::Stopped,
            GuestState::Failed,
        ] {
            assert_eq!(GuestState::parse(s.as_str()), Some(s));
        }
        assert_eq!(GuestState::parse("bogus"), None);
    }
}
