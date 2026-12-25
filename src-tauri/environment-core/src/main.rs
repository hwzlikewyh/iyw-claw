mod activation;
mod activation_journal;
mod archive;
mod browser_selection;
mod client;
mod computer_driver;
#[path = "../../distribution-platform.rs"]
mod distribution_platform;
#[path = "../../system-compatibility.rs"]
mod system_compatibility;
mod download;
mod failure;
mod install;
mod inventory;
mod macos_git;
mod maintenance;
mod model;
mod paths;
mod progress;
mod retry;
#[path = "../../shared-python.rs"]
mod shared_python;

use std::process::ExitCode;

use anyhow::{bail, Context, Result};

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("iyw-environment: {error:#}");
            write_failure(&error);
            ExitCode::from(failure::exit_code(&error))
        }
    }
}

fn write_failure(error: &anyhow::Error) {
    if !std::env::args().any(|arg| matches!(arg.as_str(), "install" | "repair")) {
        return;
    }
    let Ok(layout) = paths::Layout::resolve() else {
        return;
    };
    if std::fs::create_dir_all(&layout.logs).is_err() {
        return;
    }
    let message = format!("{error:#}");
    let _ = std::fs::write(layout.logs.join("last-error.log"), &message);
    #[cfg(windows)]
    {
        let bytes: Vec<u8> = message
            .chars()
            .take(900)
            .collect::<String>()
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let _ = std::fs::write(layout.logs.join("last-error.txt"), bytes);
    }
}

fn run() -> Result<u8> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    progress::configure(option(&args, "--progress-file"))?;
    let command = args.first().map(String::as_str).unwrap_or("diagnose");
    match command {
        "diagnose" => install::diagnose(),
        "check-updates" | "cache-update" | "apply-update" => {
            let version = option(&args, "--app-version").context("--app-version is required")?;
            let component = option(&args, "--components");
            let expected = option(&args, "--expected");
            install::updates::run(&version, command, (component, expected))?;
            Ok(0)
        }
        "install" => run_install(&args[1..]),
        "repair" => run_repair(&args[1..]),
        "install-computer-driver" => {
            let version = option(&args, "--app-version").context("--app-version is required")?;
            let transaction = install::prepare_computer_driver(&version)?;
            install::commit(Some(&transaction))?;
            Ok(0)
        }
        "remove-computer-driver" => {
            computer_driver::remove()?;
            Ok(0)
        }
        "--version" | "-V" => {
            println!("iyw-environment {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        "--identity" => {
            println!(
                "{}",
                serde_json::json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "target": env!("IYW_ENVIRONMENT_TARGET_TRIPLE"),
                    "distributionTarget": distribution_platform::TARGET,
                    "installerProtocol": 2,
                })
            );
            Ok(0)
        }
        _ => bail!("unsupported command: {command}"),
    }
}

fn run_install(args: &[String]) -> Result<u8> {
    let phase = option(args, "--phase").context("--phase is required")?;
    match phase.as_str() {
        "prepare" => {
            let version = option(args, "--app-version").context("--app-version is required")?;
            if args.iter().any(|arg| arg == "--initialize-defaults") {
                let transaction = install::prepare_defaults(&version)?;
                println!("prepared-transaction:{transaction}");
            } else {
                install::prepare(&version)?;
            }
            Ok(0)
        }
        "commit" => {
            install::commit(option(args, "--transaction-id").as_deref())?;
            Ok(0)
        }
        "recover" => {
            install::recover(option(args, "--transaction-id").as_deref())?;
            Ok(0)
        }
        _ => bail!("unsupported install phase: {phase}"),
    }
}

fn run_repair(args: &[String]) -> Result<u8> {
    let version = option(args, "--app-version")
        .or_else(inventory::current_pc_version)
        .context("repair requires an installed environment or --app-version")?;
    let components = option(args, "--components")
        .map(|value| value.split(',').map(str::to_string).collect::<Vec<_>>());
    if let Some(components) = &components {
        if components.is_empty()
            || components
                .iter()
                .any(|id| paths::safe_segment(id, "component").is_err())
        {
            bail!("repair component selection is invalid")
        }
    }
    let transaction = install::prepare_repair(&version, components.as_deref())?;
    install::commit(Some(&transaction))?;
    Ok(0)
}

fn option(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].clone())
}
