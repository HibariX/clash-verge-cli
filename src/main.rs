mod app_config;
mod cli;
mod controller;
mod display;
mod profiles;
mod timefmt;
mod tui;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Commands, ModeCommand, ProfileCommand, ProxyCommand};
use controller::{ControllerClient, RuntimeMode, resolve_clash_verge_dir_path, resolve_connection};
use display::{pad_display_end, pad_display_start};
use profiles::{
    ProfilesRepository, byte_label, display_name, file_name, format_epoch, format_path, is_current,
};

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let connection_options = cli.connection_options();
    let clash_verge_dir = cli.clash_verge_dir.clone();

    match cli.command {
        Commands::Status => {
            let client = runtime_client(&connection_options)?;
            run_status(&client).await
        }
        Commands::Mode { command } => {
            let client = runtime_client(&connection_options)?;
            run_mode(&client, command).await
        }
        Commands::Proxy { command } => {
            let client = runtime_client(&connection_options)?;
            run_proxy(&client, command).await
        }
        Commands::Profile { command } => run_profile(clash_verge_dir, command),
        Commands::Tui => {
            let client = runtime_client(&connection_options)?;
            let clash_verge_root = match clash_verge_dir {
                Some(path) => Some(resolve_clash_verge_dir_path(Some(path))?),
                None => resolve_clash_verge_dir_path(None).ok(),
            };
            tui::run(client, clash_verge_root).await
        }
    }
}

fn runtime_client(connection_options: &controller::ConnectionOptions) -> Result<ControllerClient> {
    let connection = resolve_connection(connection_options)?;
    Ok(ControllerClient::new(connection))
}

async fn run_status(client: &ControllerClient) -> Result<()> {
    let snapshot = client.fetch_snapshot().await?;

    println!("Controller: {}", client.connection().label());
    println!("Source: {}", client.connection().source());
    println!("Version: {}", snapshot.version.display_version());
    println!("Mode: {}", snapshot.config.mode_label());
    println!("HTTP Port: {}", format_port(snapshot.config.port));
    println!("SOCKS Port: {}", format_port(snapshot.config.socks_port));
    println!("Mixed Port: {}", format_port(snapshot.config.mixed_port));
    println!(
        "External Controller: {}",
        snapshot
            .config
            .external_controller
            .as_deref()
            .filter(|value| !value.is_empty())
            .unwrap_or("<disabled>")
    );
    println!(
        "HTTP Secret: {}",
        if snapshot
            .config
            .secret
            .as_deref()
            .is_some_and(|value| !value.is_empty())
        {
            "<set>"
        } else {
            "<empty>"
        }
    );
    println!("Proxy Groups: {}", snapshot.groups.len());

    Ok(())
}

async fn run_mode(client: &ControllerClient, command: ModeCommand) -> Result<()> {
    match command {
        ModeCommand::Get => {
            let config = client.get_base_config().await?;
            println!("{}", config.mode_label());
        }
        ModeCommand::Set { mode } => {
            client.set_mode(mode).await?;
            let config = client.get_base_config().await?;
            println!("mode -> {}", config.mode_label());
        }
    }

    Ok(())
}

async fn run_proxy(client: &ControllerClient, command: ProxyCommand) -> Result<()> {
    match command {
        ProxyCommand::Groups => {
            let groups = client.get_proxy_groups().await?;
            if groups.is_empty() {
                println!("no proxy groups returned by controller");
                return Ok(());
            }

            println!(
                "{:<24} {:<12} {:<24} {:>5}",
                "NAME", "TYPE", "CURRENT", "COUNT"
            );
            for group in groups {
                println!(
                    "{} {} {} {}",
                    pad_display_end(&group.name, 24),
                    pad_display_end(&group.kind, 12),
                    pad_display_end(group.current.as_deref().unwrap_or("-"), 24),
                    pad_display_start(&group.member_count().to_string(), 5)
                );
            }
        }
        ProxyCommand::Use { group, node } => {
            client.set_proxy(&group, &node).await?;
            println!("{group} -> {node}");
        }
    }

    Ok(())
}

fn run_profile(clash_verge_dir: Option<std::path::PathBuf>, command: ProfileCommand) -> Result<()> {
    let root = resolve_clash_verge_dir_path(clash_verge_dir)?;
    let profiles = ProfilesRepository::load(root)?;

    match command {
        ProfileCommand::Ls => {
            println!(
                "{} {} {} {} {}",
                pad_display_end("CUR", 3),
                pad_display_end("UID", 12),
                pad_display_end("TYPE", 10),
                pad_display_end("NAME", 24),
                pad_display_end("FILE", 22)
            );

            for item in profiles.profiles() {
                println!(
                    "{} {} {} {} {}",
                    pad_display_end(if is_current(&profiles, item) { "*" } else { "" }, 3),
                    pad_display_end(&item.uid, 12),
                    pad_display_end(&item.kind, 10),
                    pad_display_end(display_name(item), 24),
                    pad_display_end(file_name(item), 22)
                );
            }
        }
        ProfileCommand::Show { profile, content } => {
            let item = profiles.resolve(&profile)?;
            println!("UID: {}", item.uid);
            println!("Type: {}", item.kind);
            println!("Name: {}", display_name(item));
            println!(
                "Current: {}",
                if is_current(&profiles, item) {
                    "yes"
                } else {
                    "no"
                }
            );
            println!("File: {}", file_name(item));
            if let Some(path) = profiles.profile_file_path(item) {
                println!("Path: {}", format_path(&path));
            }
            if let Some(url) = item.url.as_deref() {
                println!("URL: {url}");
            }
            if let Some(home) = item.home.as_deref() {
                println!("Home: {home}");
            }
            if let Some(updated) = item.updated {
                println!("Updated: {}", format_epoch(Some(updated)));
            }

            if !item.selected.is_empty() {
                println!("Selections:");
                for selected in &item.selected {
                    println!("  {} -> {}", selected.name, selected.now);
                }
            }

            if let Some(extra) = item.extra.as_ref() {
                println!("Usage Upload: {}", byte_label(extra.upload));
                println!("Usage Download: {}", byte_label(extra.download));
                println!("Usage Total: {}", byte_label(extra.total));
                if let Some(expire) = extra.expire {
                    println!("Expire: {}", format_epoch(Some(expire)));
                }
            }

            if content {
                println!();
                println!("--- content ---");
                println!("{}", profiles.read_profile_content(item)?);
            }
        }
    }

    Ok(())
}

fn format_port(port: Option<u16>) -> String {
    port.map(|value| value.to_string())
        .unwrap_or_else(|| "-".to_string())
}

#[allow(dead_code)]
fn _mode_label(mode: RuntimeMode) -> &'static str {
    mode.as_api_str()
}
