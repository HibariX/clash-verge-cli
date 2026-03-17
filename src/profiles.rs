use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};
use reqwest::{Proxy, header::HeaderMap};
use serde::{Deserialize, Serialize};
use serde_yaml::Value;
use url::Url;

use crate::timefmt;

const PROFILES_HEADER: &str = "# Profiles Config for Clash Verge\n\n";
const DEFAULT_UPDATE_INTERVAL: u64 = 1440;
const DIRECT_FETCH_TIMEOUT: Duration = Duration::from_secs(15);
const REMOTE_MERGE_TEMPLATE: &str = "# Profile Enhancement Merge Template for Clash Verge\n";
const REMOTE_RULES_TEMPLATE: &str = "# Profile Enhancement Rules Template for Clash Verge\n\nprepend: []\n\nappend: []\n\ndelete: []\n";
const REMOTE_PROXIES_TEMPLATE: &str = "# Profile Enhancement Proxies Template for Clash Verge\n\nprepend: []\n\nappend: []\n\ndelete: []\n";
const REMOTE_GROUPS_TEMPLATE: &str = "# Profile Enhancement Groups Template for Clash Verge\n\nprepend: []\n\nappend: []\n\ndelete: []\n";
const REMOTE_SCRIPT_TEMPLATE: &str = "// Define main function (script entry)\n\nfunction main(config, profileName) {\n  return config;\n}\n";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfilesConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
    #[serde(default)]
    pub items: Vec<ProfileItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileItem {
    pub uid: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selected: Vec<ProfileSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<ProfileExtra>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<ProfileOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileSelection {
    pub name: String,
    pub now: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileExtra {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expire: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProfileOption {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_interval: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_auto_update: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxies: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub groups: Option<String>,
}

struct RemoteProfilePayload {
    content: String,
    extra: Option<ProfileExtra>,
    home: Option<String>,
    update_interval: Option<u64>,
}

pub struct ProfilesRepository {
    root: PathBuf,
    config: ProfilesConfig,
}

impl ProfilesRepository {
    pub fn load(root: PathBuf) -> Result<Self> {
        let profiles_path = root.join("profiles.yaml");
        let raw = fs::read_to_string(&profiles_path)
            .with_context(|| format!("failed to read {}", profiles_path.display()))?;
        let config = serde_yaml::from_str::<ProfilesConfig>(&raw)
            .with_context(|| format!("failed to parse {}", profiles_path.display()))?;

        Ok(Self { root, config })
    }

    pub fn profiles(&self) -> &[ProfileItem] {
        &self.config.items
    }

    pub fn main_profiles(&self) -> Vec<&ProfileItem> {
        self.config
            .items
            .iter()
            .filter(|item| is_main_profile(item))
            .collect()
    }

    pub fn current_uid(&self) -> Option<&str> {
        self.config.current.as_deref()
    }

    pub fn current(&self) -> Option<&ProfileItem> {
        self.current_uid().and_then(|uid| self.by_uid(uid))
    }

    pub fn resolve(&self, query: &str) -> Result<&ProfileItem> {
        if query.eq_ignore_ascii_case("current") {
            return self
                .current()
                .ok_or_else(|| anyhow!("no current profile configured"));
        }

        self.by_uid(query)
            .or_else(|| self.by_name(query))
            .ok_or_else(|| anyhow!("profile not found: {query}"))
    }

    pub fn profile_file_path(&self, item: &ProfileItem) -> Option<PathBuf> {
        item.file
            .as_ref()
            .map(|file| self.root.join("profiles").join(file))
    }

    pub fn read_profile_content(&self, item: &ProfileItem) -> Result<String> {
        let Some(path) = self.profile_file_path(item) else {
            bail!("profile {} has no file entry", item.uid);
        };

        fs::read_to_string(&path).with_context(|| format!("failed to read {}", path.display()))
    }

    pub async fn add_remote(
        &mut self,
        url: &str,
        proxy_url: Option<&str>,
    ) -> Result<(String, String)> {
        let url = normalize_profile_url(url)?;
        let payload = fetch_remote_profile(&url, proxy_url).await?;
        let name = infer_profile_name(&url, payload.home.as_deref());
        let updated = epoch_now();

        let mut reserved = self
            .config
            .items
            .iter()
            .map(|item| item.uid.clone())
            .collect::<HashSet<_>>();

        let merge_uid = next_unique_uid(&reserved);
        reserved.insert(merge_uid.clone());
        let script_uid = next_unique_uid(&reserved);
        reserved.insert(script_uid.clone());
        let rules_uid = next_unique_uid(&reserved);
        reserved.insert(rules_uid.clone());
        let proxies_uid = next_unique_uid(&reserved);
        reserved.insert(proxies_uid.clone());
        let groups_uid = next_unique_uid(&reserved);
        reserved.insert(groups_uid.clone());
        let remote_uid = next_unique_uid(&reserved);

        self.write_profile_file(&format!("{merge_uid}.yaml"), REMOTE_MERGE_TEMPLATE)?;
        self.write_profile_file(&format!("{script_uid}.js"), REMOTE_SCRIPT_TEMPLATE)?;
        self.write_profile_file(&format!("{rules_uid}.yaml"), REMOTE_RULES_TEMPLATE)?;
        self.write_profile_file(&format!("{proxies_uid}.yaml"), REMOTE_PROXIES_TEMPLATE)?;
        self.write_profile_file(&format!("{groups_uid}.yaml"), REMOTE_GROUPS_TEMPLATE)?;
        self.write_profile_file(&format!("{remote_uid}.yaml"), &payload.content)?;

        self.config.items.push(helper_item(
            merge_uid.clone(),
            "merge",
            format!("{merge_uid}.yaml"),
            updated,
        ));
        self.config.items.push(helper_item(
            script_uid.clone(),
            "script",
            format!("{script_uid}.js"),
            updated,
        ));
        self.config.items.push(helper_item(
            rules_uid.clone(),
            "rules",
            format!("{rules_uid}.yaml"),
            updated,
        ));
        self.config.items.push(helper_item(
            proxies_uid.clone(),
            "proxies",
            format!("{proxies_uid}.yaml"),
            updated,
        ));
        self.config.items.push(helper_item(
            groups_uid.clone(),
            "groups",
            format!("{groups_uid}.yaml"),
            updated,
        ));
        self.config.items.push(ProfileItem {
            uid: remote_uid.clone(),
            kind: "remote".to_string(),
            name: Some(name.clone()),
            file: Some(format!("{remote_uid}.yaml")),
            url: Some(url),
            selected: Vec::new(),
            extra: payload.extra,
            updated: Some(updated),
            option: Some(ProfileOption {
                update_interval: Some(payload.update_interval.unwrap_or(DEFAULT_UPDATE_INTERVAL)),
                allow_auto_update: Some(true),
                merge: Some(merge_uid),
                script: Some(script_uid),
                rules: Some(rules_uid),
                proxies: Some(proxies_uid),
                groups: Some(groups_uid),
            }),
            home: payload.home,
        });

        if self.config.current.is_none() {
            self.config.current = Some(remote_uid.clone());
        }

        self.save()?;
        Ok((remote_uid, name))
    }

    pub async fn edit_remote(
        &mut self,
        uid: &str,
        name: &str,
        url: &str,
        proxy_url: Option<&str>,
    ) -> Result<()> {
        let name = normalize_profile_name(name)?;
        let url = normalize_profile_url(url)?;
        let snapshot = self
            .by_uid(uid)
            .cloned()
            .ok_or_else(|| anyhow!("profile not found: {uid}"))?;

        if snapshot.kind != "remote" {
            bail!("only remote subscriptions can be edited");
        }

        let payload = if snapshot.url.as_deref() != Some(url.as_str()) {
            Some(fetch_remote_profile(&url, proxy_url).await?)
        } else {
            None
        };

        if let Some(payload) = payload.as_ref() {
            let Some(path) = self.profile_file_path(&snapshot) else {
                bail!("profile {} has no file entry", snapshot.uid);
            };
            self.write_path(&path, &payload.content)?;
        }

        let item = self
            .by_uid_mut(uid)
            .ok_or_else(|| anyhow!("profile not found: {uid}"))?;
        item.name = Some(name);
        item.url = Some(url);

        if let Some(payload) = payload {
            item.updated = Some(epoch_now());
            if payload.extra.is_some() {
                item.extra = payload.extra;
            }
            if payload.home.is_some() {
                item.home = payload.home;
            }
            item.option
                .get_or_insert_with(ProfileOption::default)
                .update_interval = Some(payload.update_interval.unwrap_or(DEFAULT_UPDATE_INTERVAL));
        }

        self.save()
    }

    pub async fn update_remote(&mut self, uid: &str, proxy_url: Option<&str>) -> Result<()> {
        let snapshot = self
            .by_uid(uid)
            .cloned()
            .ok_or_else(|| anyhow!("profile not found: {uid}"))?;

        if snapshot.kind != "remote" {
            bail!("only remote subscriptions can be updated");
        }

        let Some(url) = snapshot.url.as_deref() else {
            bail!("remote profile {} has no url entry", snapshot.uid);
        };
        let payload = fetch_remote_profile(url, proxy_url).await?;
        let Some(path) = self.profile_file_path(&snapshot) else {
            bail!("profile {} has no file entry", snapshot.uid);
        };
        self.write_path(&path, &payload.content)?;

        let item = self
            .by_uid_mut(uid)
            .ok_or_else(|| anyhow!("profile not found: {uid}"))?;
        item.updated = Some(epoch_now());
        if payload.extra.is_some() {
            item.extra = payload.extra;
        }
        if payload.home.is_some() {
            item.home = payload.home;
        }
        item.option
            .get_or_insert_with(ProfileOption::default)
            .update_interval = Some(payload.update_interval.unwrap_or(DEFAULT_UPDATE_INTERVAL));

        self.save()
    }

    pub fn delete_profile(&mut self, uid: &str) -> Result<String> {
        let snapshot = self
            .by_uid(uid)
            .cloned()
            .ok_or_else(|| anyhow!("profile not found: {uid}"))?;

        let mut removed_uids = HashSet::from([snapshot.uid.clone()]);
        if let Some(option) = snapshot.option.as_ref() {
            for helper_uid in [
                option.merge.as_deref(),
                option.script.as_deref(),
                option.rules.as_deref(),
                option.proxies.as_deref(),
                option.groups.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                removed_uids.insert(helper_uid.to_string());
            }
        }

        let removed_items = self
            .config
            .items
            .iter()
            .filter(|item| removed_uids.contains(&item.uid))
            .cloned()
            .collect::<Vec<_>>();

        self.config
            .items
            .retain(|item| !removed_uids.contains(&item.uid));

        for item in removed_items {
            if let Some(path) = self.profile_file_path(&item) {
                remove_file_if_exists(&path)?;
            }
        }

        if self.config.current.as_deref() == Some(uid) {
            self.config.current = self
                .main_profiles()
                .into_iter()
                .next()
                .map(|item| item.uid.clone());
        }

        self.save()?;
        Ok(display_name(&snapshot).to_string())
    }

    fn save(&self) -> Result<()> {
        let profiles_path = self.root.join("profiles.yaml");
        let mut body = serde_yaml::to_string(&self.config)
            .with_context(|| format!("failed to serialize {}", profiles_path.display()))?;
        if let Some(stripped) = body.strip_prefix("---\n") {
            body = stripped.to_string();
        }

        fs::write(&profiles_path, format!("{PROFILES_HEADER}{body}"))
            .with_context(|| format!("failed to write {}", profiles_path.display()))
    }

    fn write_profile_file(&self, file_name: &str, content: &str) -> Result<()> {
        self.write_path(&self.root.join("profiles").join(file_name), content)
    }

    fn write_path(&self, path: &Path, content: &str) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }

        fs::write(path, content).with_context(|| format!("failed to write {}", path.display()))
    }

    fn by_uid(&self, uid: &str) -> Option<&ProfileItem> {
        self.config.items.iter().find(|item| item.uid == uid)
    }

    fn by_uid_mut(&mut self, uid: &str) -> Option<&mut ProfileItem> {
        self.config.items.iter_mut().find(|item| item.uid == uid)
    }

    fn by_name(&self, name: &str) -> Option<&ProfileItem> {
        self.config.items.iter().find(|item| {
            item.name
                .as_deref()
                .is_some_and(|value| value.eq_ignore_ascii_case(name))
        })
    }
}

pub fn display_name(item: &ProfileItem) -> &str {
    item.name.as_deref().unwrap_or("-")
}

pub fn file_name(item: &ProfileItem) -> &str {
    item.file.as_deref().unwrap_or("-")
}

pub fn is_current(config: &ProfilesRepository, item: &ProfileItem) -> bool {
    config.current_uid() == Some(item.uid.as_str())
}

pub fn is_main_profile(item: &ProfileItem) -> bool {
    matches!(item.kind.as_str(), "remote" | "local")
}

pub fn byte_label(value: Option<u64>) -> String {
    let Some(value) = value else {
        return "-".to_string();
    };

    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = value as f64;
    let mut unit = 0usize;
    while size >= 1024.0 && unit + 1 < UNITS.len() {
        size /= 1024.0;
        unit += 1;
    }

    if unit == 0 {
        format!("{value} {}", UNITS[unit])
    } else {
        format!("{size:.2} {}", UNITS[unit])
    }
}

pub fn format_epoch(value: Option<i64>) -> String {
    timefmt::format_epoch_seconds(value)
}

pub fn format_path(path: &Path) -> String {
    path.display().to_string()
}

async fn fetch_remote_profile(url: &str, proxy_url: Option<&str>) -> Result<RemoteProfilePayload> {
    let mut attempts = vec![None];
    if let Some(proxy) = proxy_url.filter(|value| !value.trim().is_empty()) {
        attempts.push(Some(proxy));
    }

    let mut last_error = None;
    for proxy in attempts {
        match fetch_remote_profile_once(url, proxy).await {
            Ok(payload) => return Ok(payload),
            Err(error) => last_error = Some(error),
        }
    }

    Err(last_error.unwrap_or_else(|| anyhow!("failed to fetch remote profile")))
}

async fn fetch_remote_profile_once(
    url: &str,
    proxy_url: Option<&str>,
) -> Result<RemoteProfilePayload> {
    let mut client_builder = reqwest::Client::builder().timeout(DIRECT_FETCH_TIMEOUT);
    if let Some(proxy) = proxy_url {
        client_builder = client_builder.proxy(
            Proxy::all(proxy).with_context(|| format!("failed to configure proxy {proxy}"))?,
        );
    }
    let client = client_builder.build()?;

    let response = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("failed to fetch remote profile from {url}"))?;

    if !response.status().is_success() {
        bail!(
            "failed to fetch remote profile with HTTP {}",
            response.status()
        );
    }

    let headers = response.headers().clone();
    let content = response.text().await?;
    validate_remote_profile_content(&content)?;

    Ok(RemoteProfilePayload {
        content,
        extra: parse_subscription_userinfo(&headers),
        home: header_value(&headers, "profile-web-page-url"),
        update_interval: header_value(&headers, "profile-update-interval")
            .and_then(|value| value.parse::<u64>().ok()),
    })
}

fn validate_remote_profile_content(content: &str) -> Result<()> {
    let value = serde_yaml::from_str::<Value>(content)
        .context("remote profile is not valid YAML or JSON")?;

    let Some(mapping) = value.as_mapping() else {
        bail!("remote profile must be a YAML mapping");
    };

    let has_proxies = mapping.contains_key(Value::String("proxies".to_string()));
    let has_proxy_providers = mapping.contains_key(Value::String("proxy-providers".to_string()));

    if has_proxies || has_proxy_providers {
        Ok(())
    } else {
        bail!("remote profile does not contain proxies or proxy-providers")
    }
}

fn parse_subscription_userinfo(headers: &HeaderMap) -> Option<ProfileExtra> {
    let raw = header_value(headers, "subscription-userinfo")?;
    let mut upload = None;
    let mut download = None;
    let mut total = None;
    let mut expire = None;

    for item in raw.split(';') {
        let mut parts = item.trim().splitn(2, '=');
        let key = parts.next()?.trim();
        let value = parts.next()?.trim();
        match key {
            "upload" => upload = value.parse::<u64>().ok(),
            "download" => download = value.parse::<u64>().ok(),
            "total" => total = value.parse::<u64>().ok(),
            "expire" => expire = value.parse::<i64>().ok(),
            _ => {}
        }
    }

    Some(ProfileExtra {
        upload,
        download,
        total,
        expire,
    })
}

fn header_value(headers: &HeaderMap, key: &str) -> Option<String> {
    headers
        .get(key)?
        .to_str()
        .ok()
        .map(|value| value.to_string())
}

fn normalize_profile_name(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        bail!("profile name must not be empty");
    }

    Ok(trimmed.to_string())
}

fn infer_profile_name(url: &str, home: Option<&str>) -> String {
    home.and_then(host_like_label)
        .or_else(|| host_like_label(url))
        .unwrap_or_else(|| "remote".to_string())
}

fn host_like_label(value: &str) -> Option<String> {
    let parsed = Url::parse(value).ok()?;
    let host = parsed.host_str()?.trim();
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

fn normalize_profile_url(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        bail!("profile url must not be empty");
    }

    let url = Url::parse(trimmed).context("profile url must be a valid absolute URL")?;
    match url.scheme() {
        "http" | "https" => Ok(url.to_string()),
        other => bail!("unsupported profile url scheme: {other}"),
    }
}

fn helper_item(uid: String, kind: &str, file: String, updated: i64) -> ProfileItem {
    ProfileItem {
        uid,
        kind: kind.to_string(),
        name: None,
        file: Some(file),
        url: None,
        selected: Vec::new(),
        extra: None,
        updated: Some(updated),
        option: None,
        home: None,
    }
}

fn next_unique_uid(existing: &HashSet<String>) -> String {
    let mut state = seed_uid_state(existing.len() as u64);

    loop {
        let mut uid = String::with_capacity(12);
        for _ in 0..12 {
            state = xorshift64(state);
            uid.push(base62_char((state % 62) as u8));
        }

        if !existing.contains(&uid) {
            return uid;
        }
    }
}

fn seed_uid_state(extra: u64) -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    xorshift64(nanos ^ extra.rotate_left(7) ^ 0x9E37_79B9_7F4A_7C15)
}

fn xorshift64(mut value: u64) -> u64 {
    value ^= value << 13;
    value ^= value >> 7;
    value ^= value << 17;
    value
}

fn base62_char(index: u8) -> char {
    match index {
        0..=9 => (b'0' + index) as char,
        10..=35 => (b'A' + (index - 10)) as char,
        _ => (b'a' + (index - 36)) as char,
    }
}

fn epoch_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn remove_file_if_exists(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("failed to remove {}", path.display())),
    }
}
