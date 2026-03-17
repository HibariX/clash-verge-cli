use std::collections::{BTreeMap, HashMap};
use std::fmt::{Display, Formatter};

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RuntimeMode {
    Rule,
    Global,
    Direct,
}

impl RuntimeMode {
    pub const fn as_api_str(self) -> &'static str {
        match self {
            Self::Rule => "rule",
            Self::Global => "global",
            Self::Direct => "direct",
        }
    }

    pub fn from_api_str(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "rule" => Some(Self::Rule),
            "global" => Some(Self::Global),
            "direct" => Some(Self::Direct),
            _ => None,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Rule => Self::Global,
            Self::Global => Self::Direct,
            Self::Direct => Self::Rule,
        }
    }
}

impl Display for RuntimeMode {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_api_str())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionInfo {
    pub version: String,
    #[serde(default)]
    pub meta: Option<serde_json::Value>,
}

impl VersionInfo {
    pub fn display_version(&self) -> String {
        if self.meta.is_some() {
            format!("{} Mihomo", self.version)
        } else {
            self.version.clone()
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct BaseConfig {
    #[serde(default)]
    pub mode: String,
    #[serde(rename = "port")]
    pub port: Option<u16>,
    #[serde(rename = "socks-port")]
    pub socks_port: Option<u16>,
    #[serde(rename = "mixed-port")]
    pub mixed_port: Option<u16>,
    #[serde(rename = "external-controller")]
    pub external_controller: Option<String>,
    #[serde(default)]
    pub secret: Option<String>,
}

impl BaseConfig {
    pub fn mode_enum(&self) -> Option<RuntimeMode> {
        RuntimeMode::from_api_str(&self.mode)
    }

    pub fn mode_label(&self) -> String {
        self.mode_enum()
            .map(|value| value.to_string())
            .unwrap_or_else(|| self.mode.clone())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProxyOverview {
    pub proxies: BTreeMap<String, ProxyNode>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProxyNode {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub now: Option<String>,
    #[serde(default)]
    pub all: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProxyDetail {
    #[serde(default)]
    pub extra: HashMap<String, ProxyExtra>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProxyExtra {
    #[serde(default)]
    pub alive: bool,
    #[serde(default)]
    pub history: Vec<DelayHistory>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DelayHistory {
    pub delay: u16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DelayResponse {
    pub delay: u16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConnectionsResponse {
    #[serde(default)]
    pub connections: Option<Vec<ConnectionInfo>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConnectionInfo {
    #[serde(default)]
    pub chains: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ProxyGroup {
    pub name: String,
    pub kind: String,
    pub current: Option<String>,
    pub members: Vec<String>,
}

impl ProxyGroup {
    pub fn member_count(&self) -> usize {
        self.members.len()
    }
}

#[derive(Debug, Clone)]
pub struct RuntimeSnapshot {
    pub version: VersionInfo,
    pub config: BaseConfig,
    pub groups: Vec<ProxyGroup>,
}
