use crate::{AnthropicClient, AnthropicError, EventStream};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    /// A text string or native content-block array (images, tools, thinking, documents).
    pub content: Value,
}

impl Message {
    pub fn new(role: Role, content: impl Into<Value>) -> Self {
        Self {
            role,
            content: content.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<Value>,
    /// Native options including tools, tool_choice, thinking, output_config and cache_control.
    #[serde(flatten)]
    pub options: Map<String, Value>,
}

impl MessageRequest {
    pub fn new(model: impl Into<String>, messages: Vec<Message>, max_tokens: u32) -> Self {
        Self {
            model: model.into(),
            messages,
            max_tokens,
            system: None,
            options: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageResponse {
    pub id: String,
    pub r#type: String,
    pub role: Role,
    pub model: String,
    pub content: Vec<Value>,
    pub stop_reason: Option<String>,
    pub stop_sequence: Option<String>,
    /// Preserves cache and service-tier usage alongside input/output token counts.
    pub usage: Value,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl MessageResponse {
    pub fn output_text(&self) -> String {
        self.content
            .iter()
            .filter(|block| block["type"] == "text")
            .filter_map(|block| block["text"].as_str())
            .collect()
    }

    /// Keep tool-use IDs and signed thinking blocks intact for the next conversation turn.
    pub fn into_message(self) -> Message {
        Message {
            role: self.role,
            content: self.content.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenCountRequest {
    pub model: String,
    pub messages: Vec<Message>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<Value>,
    #[serde(flatten)]
    pub options: Map<String, Value>,
}

impl TokenCountRequest {
    pub fn new(model: impl Into<String>, messages: Vec<Message>) -> Self {
        Self {
            model: model.into(),
            messages,
            system: None,
            options: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct TokenCountResponse {
    pub input_tokens: u64,
}

impl AnthropicClient {
    pub async fn create_message(
        &self,
        request: MessageRequest,
    ) -> Result<MessageResponse, AnthropicError> {
        Ok(serde_json::from_value(
            self.create_message_json(serde_json::to_value(request)?)
                .await?,
        )?)
    }

    pub async fn create_message_json(&self, body: Value) -> Result<Value, AnthropicError> {
        self.post_json(
            "/messages",
            crab_conductor_http::streaming_body(body, false)?,
        )
        .await
    }

    pub async fn create_message_stream(
        &self,
        request: MessageRequest,
    ) -> Result<EventStream, AnthropicError> {
        self.create_message_stream_json(serde_json::to_value(request)?)
            .await
    }

    pub async fn create_message_stream_json(
        &self,
        body: Value,
    ) -> Result<EventStream, AnthropicError> {
        self.post_stream("/messages", body).await
    }

    pub async fn count_tokens(
        &self,
        request: TokenCountRequest,
    ) -> Result<TokenCountResponse, AnthropicError> {
        Ok(serde_json::from_value(
            self.count_tokens_json(serde_json::to_value(request)?)
                .await?,
        )?)
    }

    pub async fn count_tokens_json(&self, body: Value) -> Result<Value, AnthropicError> {
        self.post_json("/messages/count_tokens", body).await
    }
}
