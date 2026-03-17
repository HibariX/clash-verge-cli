use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use dirs::data_dir;
use serde::Deserialize;
use url::Url;

const CLASH_VERGE_APP_ID: &str = "io.github.clash-verge-rev.clash-verge-rev";

#[derive(Debug, Clone, Default)]
pub struct ConnectionOptions {
    pub controller: Option<String>,
    pub secret: Option<String>,
    pub socket: Option<PathBuf>,
    pub clash_verge_dir: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct ResolvedConnection {
    transport: ConnectionTransport,
    source: String,
}

#[derive(Debug, Clone)]
pub enum ConnectionTransport {
    Http {
        base_url: Url,
        secret: Option<String>,
    },
    #[cfg(unix)]
    UnixSocket { socket_path: PathBuf },
}

impl ResolvedConnection {
    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn label(&self) -> String {
        match &self.transport {
            ConnectionTransport::Http { base_url, .. } => base_url.to_string(),
            #[cfg(unix)]
            ConnectionTransport::UnixSocket { socket_path } => {
                format!("unix://{}", socket_path.display())
            }
        }
    }

    pub fn transport(&self) -> &ConnectionTransport {
        &self.transport
    }
}

#[derive(Debug, Deserialize)]
struct ClashVergeConfig {
    #[serde(rename = "external-controller")]
    external_controller: Option<String>,
    secret: Option<String>,
}

pub fn resolve_connection(options: &ConnectionOptions) -> Result<ResolvedConnection> {
    if let Some(socket_path) = options.socket.clone() {
        return Ok(ResolvedConnection {
            transport: ConnectionTransport::socket(socket_path)?,
            source: "explicit --socket".to_string(),
        });
    }

    if let Some(controller) = options.controller.as_deref() {
        return Ok(ResolvedConnection {
            transport: ConnectionTransport::http(controller, options.secret.clone())?,
            source: "explicit --controller".to_string(),
        });
    }

    let clash_verge_dir = options
        .clash_verge_dir
        .clone()
        .or_else(default_clash_verge_dir);

    if let Some(config_dir) = clash_verge_dir {
        #[cfg(unix)]
        for socket_path in socket_candidates(&config_dir) {
            if socket_path.exists() {
                return Ok(ResolvedConnection {
                    transport: ConnectionTransport::socket(socket_path.clone())?,
                    source: format!("auto-discovered socket {}", socket_path.display()),
                });
            }
        }

        let config_path = config_dir.join("config.yaml");
        if config_path.exists() {
            let raw = fs::read_to_string(&config_path)
                .with_context(|| format!("failed to read {}", config_path.display()))?;
            let config: ClashVergeConfig = serde_yaml::from_str(&raw)
                .with_context(|| format!("failed to parse {}", config_path.display()))?;

            if let Some(controller) = config.external_controller.as_deref() {
                let controller = controller.trim();
                if !controller.is_empty() {
                    return Ok(ResolvedConnection {
                        transport: ConnectionTransport::http(
                            controller,
                            options.secret.clone().or(config.secret),
                        )?,
                        source: format!("auto-discovered from {}", config_path.display()),
                    });
                }
            }
        }
    }

    bail!(
        "failed to resolve a Clash Verge controller; pass --socket, or --controller, or ensure Clash Verge is running"
    )
}

pub fn resolve_clash_verge_dir_path(explicit: Option<PathBuf>) -> Result<PathBuf> {
    let path = explicit
        .or_else(default_clash_verge_dir)
        .ok_or_else(|| anyhow::anyhow!("failed to resolve Clash Verge config directory"))?;

    if !path.exists() {
        bail!(
            "Clash Verge config directory does not exist: {}",
            path.display()
        );
    }

    Ok(path)
}

impl ConnectionTransport {
    fn http(value: &str, secret: Option<String>) -> Result<Self> {
        let base_url = normalize_controller(value)?;
        Ok(Self::Http { base_url, secret })
    }

    #[cfg(unix)]
    fn socket(socket_path: PathBuf) -> Result<Self> {
        if socket_path.as_os_str().is_empty() {
            bail!("socket path must not be empty");
        }
        Ok(Self::UnixSocket { socket_path })
    }
}

fn normalize_controller(value: &str) -> Result<Url> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        bail!("controller URL must not be empty");
    }

    let full = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with(':') {
        format!("http://127.0.0.1{trimmed}")
    } else {
        format!("http://{trimmed}")
    };

    let mut url = Url::parse(&full)?;
    url.set_path("");
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

fn default_clash_verge_dir() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join(CLASH_VERGE_APP_ID))
}

#[cfg(unix)]
fn socket_candidates(config_dir: &PathBuf) -> Vec<PathBuf> {
    vec![
        PathBuf::from("/tmp/verge/verge-mihomo.sock"),
        config_dir.join("verge").join("verge-mihomo.sock"),
    ]
}
