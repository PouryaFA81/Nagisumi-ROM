// SPDX-License-Identifier: GPL-3.0-or-later
//! nagisumid: applies the declarative config and tracks OTA
//! state. Baseline scope: validate + apply theme/config state
//! and maintain the OTA state machine. Network OTA transport
//! lands with the Phase 6 update design; until then the daemon
//! reports `ota = idle` honestly instead of pretending to check.

use nagisumi_config::{resolve_theme, Config};
use nagisumid::{config_fingerprint, seed_config_if_missing, StateStore};

/// Read-only default config shipped in the image; seeded to
/// the live `/data` config on first boot.
const SEED_CONFIG: &str = "/system/etc/nagisumi/nagisumi.toml";
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

struct Args {
    config: PathBuf,
    state: PathBuf,
    themes: PathBuf,
    check: bool,
    once: bool,
    poll_secs: u64,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        config: PathBuf::from("/data/nagisumi/nagisumi.toml"),
        state: PathBuf::from("/data/nagisumi/state.txt"),
        themes: PathBuf::from("/data/nagisumi/themes"),
        check: false,
        once: false,
        poll_secs: 30,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--check" => args.check = true,
            "--once" => args.once = true,
            "--config" => {
                args.config = PathBuf::from(it.next().ok_or("--config needs a path")?);
            }
            "--state" => {
                args.state = PathBuf::from(it.next().ok_or("--state needs a path")?);
            }
            "--themes" => {
                args.themes = PathBuf::from(it.next().ok_or("--themes needs a path")?);
            }
            "--poll-secs" => {
                let v = it.next().ok_or("--poll-secs needs a number")?;
                args.poll_secs = v.parse().map_err(|_| "--poll-secs must be a number")?;
            }
            "--help" | "-h" => {
                println!(
                    "nagisumid — Nagisumi ROM system daemon\n\n\
                     USAGE: nagisumid [--check] [--once] [--config PATH] [--state PATH]\n\
                     \x20                [--themes DIR] [--poll-secs N]\n\n\
                     --check   validate the config, print status, exit (0 = valid)\n\
                     --once    apply the config once and exit\n\
                     (default) apply, then poll the config for changes"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument `{other}` (try --help)")),
        }
    }
    Ok(args)
}

fn load_config(path: &PathBuf) -> Result<(Config, String), String> {
    match seed_config_if_missing(path, std::path::Path::new(SEED_CONFIG)) {
        Ok(true) => println!("nagisumid: seeded {} from {SEED_CONFIG}", path.display()),
        Ok(false) => {}
        Err(e) => eprintln!("nagisumid: cannot seed {}: {e}", path.display()),
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let cfg = Config::parse_and_validate(&text).map_err(|e| e.to_string())?;
    Ok((cfg, text))
}

fn apply_once(args: &Args, store: &StateStore) -> Result<(), String> {
    let (cfg, text) = load_config(&args.config)?;
    let (mut state, recovery) = store.load();
    if let Some(err) = recovery {
        eprintln!("nagisumid: recovered from unreadable state: {err}");
    }
    let (theme, theme_err) = resolve_theme(&args.themes, &cfg.theme_name);
    if let Some(err) = theme_err {
        eprintln!(
            "nagisumid: theme `{}` unusable, fell back to ink: {err}",
            cfg.theme_name
        );
    }
    let fingerprint = config_fingerprint(&text);
    if state.config_hash != fingerprint || state.applied_theme != theme.name {
        state.config_hash = fingerprint;
        state.applied_theme = theme.name.clone();
        store
            .save(&state)
            .map_err(|e| format!("cannot save state: {e}"))?;
        println!(
            "nagisumid: applied config (theme={}, accent={}, ota={})",
            theme.name,
            cfg.theme_accent,
            state.ota.as_str()
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("nagisumid: {e}");
            return ExitCode::from(2);
        }
    };
    let store = StateStore::new(args.state.clone());

    if args.check {
        return match load_config(&args.config) {
            Ok((cfg, _)) => {
                let (state, _) = store.load();
                println!(
                    "config ok: theme={} channel={} ai={} linux={} ota_state={}",
                    cfg.theme_name,
                    cfg.channel,
                    if cfg.ai_enabled {
                        &cfg.ai_provider
                    } else {
                        "off"
                    },
                    if cfg.linux_enabled {
                        &cfg.linux_distro
                    } else {
                        "off"
                    },
                    state.ota.as_str()
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("nagisumid: {e}");
                ExitCode::from(1)
            }
        };
    }

    loop {
        if let Err(e) = apply_once(&args, &store) {
            eprintln!("nagisumid: {e}");
            if args.once {
                return ExitCode::from(1);
            }
        }
        if args.once {
            return ExitCode::SUCCESS;
        }
        thread::sleep(Duration::from_secs(args.poll_secs.max(1)));
    }
}
