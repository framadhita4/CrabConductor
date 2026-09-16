use reqwest::{Client, RequestBuilder};
use serde::Deserialize;

use crate::error::OpenAIError;

#[derive(Clone)]
pub struct ClientConfig {
    pub api_key: String,
    pub base_url: String,
    pub organization: Option<String>,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            api_key: std::env::var("OPENAI_API_KEY").unwrap_or_default(),
            base_url: std::env::var("OPENAI_BASE_URL")
                .unwrap_or_else(|_| "https://api.openai.com/v1".into()),
            organization: std::env::var("OPENAI_ORGANIZATION").ok(),
        }
    }
}

impl ClientConfig {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            ..Default::default()
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }
}

#[derive(Clone)]
pub struct OpenAIClient {
    http_client: Client,
    config: ClientConfig,
}

impl OpenAIClient {
    pub fn new(config: ClientConfig) -> Self {
        Self {
            http_client: Client::new(),
            config,
        }
    }

    /// Supply a client with custom timeouts, proxy, TLS, or default headers (e.g. OpenAI-Project).
    pub fn with_http_client(config: ClientConfig, http_client: Client) -> Self {
        Self {
            config,
            http_client,
        }
    }

    pub fn config(&self) -> &ClientConfig {
        &self.config
    }

    pub(crate) fn build_request(&self, method: reqwest::Method, path: &str) -> RequestBuilder {
        let url = format!("{}{}", self.config.base_url.trim_end_matches('/'), path);
        let mut builder = self
            .http_client
            .request(method, &url)
            .header("Authorization", format!("Bearer {}", self.config.api_key));

        if let Some(org) = &self.config.organization {
            builder = builder.header("OpenAI-Organization", org);
        }

        builder
    }

    pub(crate) async fn execute<T: for<'de> Deserialize<'de>>(
        &self,
        request: RequestBuilder,
    ) -> Result<T, OpenAIError> {
        crab_conductor_http::execute(request).await
    }

    /// Send a provider-native JSON body, preserving all supported API fields.
    pub async fn post_json(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, OpenAIError> {
        validate_path(path)?;
        self.execute(self.build_request(reqwest::Method::POST, path).json(&body))
            .await
    }

    pub async fn get_json(&self, path: &str) -> Result<serde_json::Value, OpenAIError> {
        validate_path(path)?;
        self.execute(self.build_request(reqwest::Method::GET, path))
            .await
    }

    pub async fn delete_json(&self, path: &str) -> Result<serde_json::Value, OpenAIError> {
        validate_path(path)?;
        self.execute(self.build_request(reqwest::Method::DELETE, path))
            .await
    }

    pub async fn post_stream(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<crab_conductor_http::EventStream, OpenAIError> {
        validate_path(path)?;
        let body = crab_conductor_http::streaming_body(body, true)?;
        crab_conductor_http::stream(self.build_request(reqwest::Method::POST, path).json(&body))
            .await
    }
}

fn validate_path(path: &str) -> Result<(), OpenAIError> {
    if !path.starts_with('/') || path.starts_with("//") {
        return Err(OpenAIError::Other(
            "endpoint path must start with a single slash".into(),
        ));
    }
    Ok(())
}

impl std::fmt::Debug for ClientConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientConfig")
            .field("api_key", &"[REDACTED]")
            .field("base_url", &self.base_url)
            .field("organization", &self.organization)
            .finish()
    }
}
