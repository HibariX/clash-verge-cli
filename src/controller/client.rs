use std::{collections::HashMap, time::Duration};

use anyhow::{Context, Result, bail};
use reqwest::{Method, RequestBuilder, Response, header};
use serde::Serialize;
use serde_json::json;
use urlencoding::encode;

use super::discovery::{ConnectionTransport, ResolvedConnection};
use super::models::{
    BaseConfig, ConnectionsResponse, DelayResponse, ProxyDetail, ProxyGroup, ProxyOverview,
    RuntimeMode, RuntimeSnapshot, VersionInfo,
};

#[derive(Debug, Clone)]
pub struct ControllerClient {
    connection: ResolvedConnection,
    timeout: Duration,
}

impl ControllerClient {
    pub fn new(connection: ResolvedConnection) -> Self {
        Self {
            connection,
            timeout: Duration::from_secs(5),
        }
    }

    pub fn connection(&self) -> &ResolvedConnection {
        &self.connection
    }

    pub async fn fetch_snapshot(&self) -> Result<RuntimeSnapshot> {
        let (version, config, groups) = tokio::join!(
            self.get_version(),
            self.get_base_config(),
            self.get_proxy_groups()
        );

        Ok(RuntimeSnapshot {
            version: version?,
            config: config?,
            groups: groups?,
        })
    }

    pub async fn get_version(&self) -> Result<VersionInfo> {
        self.send_json(Method::GET, "/version").await
    }

    pub async fn get_base_config(&self) -> Result<BaseConfig> {
        self.send_json(Method::GET, "/configs").await
    }

    pub async fn set_mode(&self, mode: RuntimeMode) -> Result<()> {
        self.send_empty(
            Method::PATCH,
            "/configs",
            Some(json!({ "mode": mode.as_api_str() })),
        )
        .await
    }

    pub async fn get_proxy_overview(&self) -> Result<ProxyOverview> {
        self.send_json(Method::GET, "/proxies").await
    }

    pub async fn get_proxy_groups(&self) -> Result<Vec<ProxyGroup>> {
        let mut groups = self
            .get_proxy_overview()
            .await?
            .proxies
            .into_values()
            .filter(|proxy| !proxy.all.is_empty())
            .map(|proxy| ProxyGroup {
                name: proxy.name,
                kind: proxy.kind,
                current: proxy.now,
                members: proxy.all,
            })
            .collect::<Vec<_>>();

        groups.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(groups)
    }

    pub async fn get_proxy_detail(&self, proxy_name: &str) -> Result<ProxyDetail> {
        self.send_json(Method::GET, &format!("/proxies/{}", encode(proxy_name)))
            .await
    }

    pub async fn get_connections(&self) -> Result<ConnectionsResponse> {
        self.send_json(Method::GET, "/connections").await
    }

    pub async fn get_proxy_delay(
        &self,
        proxy_name: &str,
        test_url: &str,
        timeout_ms: u64,
    ) -> Result<u16> {
        let proxy_name = encode(proxy_name);
        let response = self
            .build_request(Method::GET, &format!("/proxies/{proxy_name}/delay"))?
            .query(&[("url", test_url), ("timeout", &timeout_ms.to_string())])
            .send()
            .await?;

        Ok(ensure_success(response, "/proxies/:name/delay")
            .await?
            .json::<DelayResponse>()
            .await
            .context("failed to decode controller response for /proxies/:name/delay")?
            .delay)
    }

    pub async fn get_group_delays(
        &self,
        group_name: &str,
        test_url: &str,
        timeout_ms: u64,
    ) -> Result<HashMap<String, u16>> {
        let group_name = encode(group_name);
        let response = self
            .build_request(Method::GET, &format!("/group/{group_name}/delay"))?
            .query(&[("url", test_url), ("timeout", &timeout_ms.to_string())])
            .send()
            .await?;

        ensure_success(response, "/group/:name/delay")
            .await?
            .json::<HashMap<String, u16>>()
            .await
            .context("failed to decode controller response for /group/:name/delay")
    }

    pub async fn set_proxy(&self, group: &str, node: &str) -> Result<()> {
        let group = encode(group);
        self.send_empty(
            Method::PUT,
            &format!("/proxies/{group}"),
            Some(json!({ "name": node })),
        )
        .await
    }

    async fn send_json<T>(&self, method: Method, path: &str) -> Result<T>
    where
        T: serde::de::DeserializeOwned,
    {
        let response = self.build_request(method, path)?.send().await?;
        ensure_success(response, path)
            .await?
            .json::<T>()
            .await
            .with_context(|| format!("failed to decode controller response for {path}"))
    }

    async fn send_empty<S>(&self, method: Method, path: &str, body: Option<S>) -> Result<()>
    where
        S: Serialize,
    {
        let mut request = self.build_request(method, path)?;
        if let Some(payload) = body {
            request = request.json(&payload);
        }

        ensure_success(request.send().await?, path).await?;
        Ok(())
    }

    fn build_request(&self, method: Method, path: &str) -> Result<RequestBuilder> {
        let path = path.trim_start_matches('/');
        let url = match self.connection.transport() {
            ConnectionTransport::Http { base_url, .. } => base_url.join(path)?,
            #[cfg(unix)]
            ConnectionTransport::UnixSocket { .. } => {
                let path = if path.is_empty() {
                    "http://localhost".to_string()
                } else {
                    format!("http://localhost/{path}")
                };
                reqwest::Url::parse(&path)?
            }
        };

        let mut builder = reqwest::Client::builder().timeout(self.timeout);
        match self.connection.transport() {
            ConnectionTransport::Http { .. } => {}
            #[cfg(unix)]
            ConnectionTransport::UnixSocket { socket_path } => {
                builder = builder.unix_socket(socket_path.clone());
            }
        }

        let client = builder.build()?;
        let mut request = client
            .request(method, url)
            .header(header::CONTENT_TYPE, "application/json");

        if let ConnectionTransport::Http {
            secret: Some(secret),
            ..
        } = self.connection.transport()
        {
            request = request.bearer_auth(secret);
        }

        Ok(request)
    }
}

async fn ensure_success(response: Response, path: &str) -> Result<Response> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }

    let body = response.text().await.unwrap_or_default();
    let body = body.trim();
    if body.is_empty() {
        bail!("controller request to {path} failed with HTTP {}", status);
    }

    bail!(
        "controller request to {path} failed with HTTP {}: {body}",
        status
    )
}
