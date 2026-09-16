use crate::{AnthropicError, EventStream};
use reqwest::{Client, Method, RequestBuilder};
use serde_json::Value;

#[derive(Clone)]
pub struct ClientConfig {
    pub api_key: String,
    /// API root including /v1. Trailing slashes are accepted.
    pub base_url: String,
    pub version: String,
    pub beta: Option<String>,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            api_key: std::env::var("ANTHROPIC_API_KEY").unwrap_or_default(),
            base_url: std::env::var("ANTHROPIC_BASE_URL")
                .unwrap_or_else(|_| "https://api.anthropic.com/v1".into()),
            version: "2023-06-01".into(),
            beta: None,
        }
    }
}

impl ClientConfig {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            ..Self::default()
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.version = version.into();
        self
    }

    pub fn with_beta(mut self, beta: impl Into<String>) -> Self {
        self.beta = Some(beta.into());
        self
    }
}

impl std::fmt::Debug for ClientConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientConfig")
            .field("api_key", &"[REDACTED]")
            .field("base_url", &self.base_url)
            .field("version", &self.version)
            .field("beta", &self.beta)
            .finish()
    }
}

#[derive(Clone)]
pub struct AnthropicClient {
    config: ClientConfig,
    http_client: Client,
}

impl AnthropicClient {
    pub fn new(config: ClientConfig) -> Self {
        Self::with_http_client(config, Client::new())
    }

    /// Supply custom timeouts, proxy, TLS or default headers.
    pub fn with_http_client(config: ClientConfig, http_client: Client) -> Self {
        Self {
            config,
            http_client,
        }
    }

    pub fn config(&self) -> &ClientConfig {
        &self.config
    }

    fn build_request(&self, method: Method, path: &str) -> Result<RequestBuilder, AnthropicError> {
        if !path.starts_with('/') || path.starts_with("//") {
            return Err(AnthropicError::Other(
                "endpoint path must start with a single slash".into(),
            ));
        }
        let url = format!("{}{}", self.config.base_url.trim_end_matches('/'), path);
        let mut request = self
            .http_client
            .request(method, url)
            .header("x-api-key", &self.config.api_key)
            .header("anthropic-version", &self.config.version);
        if let Some(beta) = &self.config.beta {
            request = request.header("anthropic-beta", beta);
        }
        Ok(request)
    }

    pub async fn post_json(&self, path: &str, body: Value) -> Result<Value, AnthropicError> {
        crab_conductor_http::execute(self.build_request(Method::POST, path)?.json(&body)).await
    }

    pub async fn get_json(&self, path: &str) -> Result<Value, AnthropicError> {
        crab_conductor_http::execute(self.build_request(Method::GET, path)?).await
    }

    pub async fn delete_json(&self, path: &str) -> Result<Value, AnthropicError> {
        crab_conductor_http::execute(self.build_request(Method::DELETE, path)?).await
    }

    pub async fn post_stream(
        &self,
        path: &str,
        body: Value,
    ) -> Result<EventStream, AnthropicError> {
        let body = crab_conductor_http::streaming_body(body, true)?;
        crab_conductor_http::stream(self.build_request(Method::POST, path)?.json(&body)).await
    }
}
