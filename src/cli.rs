use std::path::PathBuf;

use clap::{Parser, Subcommand};

use crate::controller::{ConnectionOptions, RuntimeMode};

#[derive(Debug, Parser)]
#[command(
    name = "cvg",
    version,
    about = "CLI and TUI controller for Clash Verge runtime",
    arg_required_else_help = true
)]
pub struct Cli {
    #[arg(
        long,
        global = true,
        help = "HTTP controller URL, e.g. http://127.0.0.1:9097"
    )]
    pub controller: Option<String>,

    #[arg(long, global = true, help = "Controller secret when using HTTP")]
    pub secret: Option<String>,

    #[arg(long, global = true, help = "Local Mihomo socket path")]
    pub socket: Option<PathBuf>,

    #[arg(long, global = true, help = "Clash Verge config directory")]
    pub clash_verge_dir: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Commands,
}

impl Cli {
    pub fn connection_options(&self) -> ConnectionOptions {
        ConnectionOptions {
            controller: self.controller.clone(),
            secret: self.secret.clone(),
            socket: self.socket.clone(),
            clash_verge_dir: self.clash_verge_dir.clone(),
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    Status,
    Mode {
        #[command(subcommand)]
        command: ModeCommand,
    },
    Proxy {
        #[command(subcommand)]
        command: ProxyCommand,
    },
    Profile {
        #[command(subcommand)]
        command: ProfileCommand,
    },
    Tui,
}

#[derive(Debug, Subcommand)]
pub enum ModeCommand {
    Get,
    Set {
        #[arg(value_enum)]
        mode: RuntimeMode,
    },
}

#[derive(Debug, Subcommand)]
pub enum ProxyCommand {
    Groups,
    Use { group: String, node: String },
}

#[derive(Debug, Subcommand)]
pub enum ProfileCommand {
    Ls,
    Show {
        profile: String,
        #[arg(long, help = "Print the profile file content")]
        content: bool,
    },
}
