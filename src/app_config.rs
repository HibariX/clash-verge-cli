use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow};
use dirs::config_dir;
use serde::{Deserialize, Serialize};

const APP_DIR_NAME: &str = "cvg";
const APP_CONFIG_FILE: &str = "config.yaml";
const APP_CONFIG_HEADER: &str = "# cvg config\n\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UiLanguage {
    ZhCn,
    En,
}

impl UiLanguage {
    pub const fn all() -> [Self; 2] {
        [Self::ZhCn, Self::En]
    }

    pub const fn is_chinese(self) -> bool {
        matches!(self, Self::ZhCn)
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::ZhCn => "简体中文",
            Self::En => "English",
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-cn",
            Self::En => "en",
        }
    }

    pub const fn tab_home(self) -> &'static str {
        match self {
            Self::ZhCn => "主页",
            Self::En => "Home",
        }
    }

    pub const fn tab_groups(self) -> &'static str {
        match self {
            Self::ZhCn => "代理",
            Self::En => "Groups",
        }
    }

    pub const fn tab_profiles(self) -> &'static str {
        match self {
            Self::ZhCn => "订阅",
            Self::En => "Profiles",
        }
    }

    pub const fn tab_settings(self) -> &'static str {
        match self {
            Self::ZhCn => "设置",
            Self::En => "Settings",
        }
    }

    pub const fn ready(self) -> &'static str {
        match self {
            Self::ZhCn => "就绪",
            Self::En => "ready",
        }
    }

    pub const fn loading(self) -> &'static str {
        match self {
            Self::ZhCn => "加载中",
            Self::En => "loading",
        }
    }

    pub const fn refreshed_label(self) -> &'static str {
        match self {
            Self::ZhCn => "刷新",
            Self::En => "refreshed",
        }
    }

    pub const fn yes(self) -> &'static str {
        match self {
            Self::ZhCn => "是",
            Self::En => "yes",
        }
    }

    pub const fn no(self) -> &'static str {
        match self {
            Self::ZhCn => "否",
            Self::En => "no",
        }
    }

    pub const fn sort_current(self) -> &'static str {
        match self {
            Self::ZhCn => "当前",
            Self::En => "current",
        }
    }

    pub const fn sort_count(self) -> &'static str {
        match self {
            Self::ZhCn => "连接数",
            Self::En => "cnt",
        }
    }

    pub const fn sort_delay(self) -> &'static str {
        match self {
            Self::ZhCn => "延迟",
            Self::En => "delay",
        }
    }

    pub const fn sort_name(self) -> &'static str {
        match self {
            Self::ZhCn => "名称",
            Self::En => "name",
        }
    }
}

impl Default for UiLanguage {
    fn default() -> Self {
        Self::ZhCn
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub language: UiLanguage,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: UiLanguage::ZhCn,
        }
    }
}

impl AppConfig {
    pub fn load_or_default() -> Result<Self> {
        let path = Self::path()?;
        if !path.exists() {
            return Ok(Self::default());
        }

        let raw = fs::read_to_string(&path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        serde_yaml::from_str::<Self>(&raw)
            .with_context(|| format!("failed to parse {}", path.display()))
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }

        let mut body = serde_yaml::to_string(self)
            .with_context(|| format!("failed to serialize {}", path.display()))?;
        if let Some(stripped) = body.strip_prefix("---\n") {
            body = stripped.to_string();
        }

        fs::write(&path, format!("{APP_CONFIG_HEADER}{body}"))
            .with_context(|| format!("failed to write {}", path.display()))
    }

    pub fn path() -> Result<PathBuf> {
        config_dir()
            .map(|dir| dir.join(APP_DIR_NAME).join(APP_CONFIG_FILE))
            .ok_or_else(|| anyhow!("failed to resolve cvg config directory"))
    }
}
