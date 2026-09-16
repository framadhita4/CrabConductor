//! Responses API. JSON input/output items preserve multimodal, reasoning and tool data.
use crate::{EventStream, OpenAIClient, OpenAIError};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponseRequest {
    pub model: String,
    pub input: Value,
    #[serde(flatten)]
    pub options: Map<String, Value>,
}

impl ResponseRequest {
    pub fn new(model: impl Into<String>, input: impl Into<Value>) -> Self {
        Self {
            model: model.into(),
            input: input.into(),
            options: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelResponse {
    pub id: String,
    pub model: String,
    pub status: String,
    pub output: Vec<Value>,
    pub usage: Option<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl ModelResponse {
    pub fn output_text(&self) -> String {
        self.output
            .iter()
            .filter(|item| item["type"] == "message")
            .filter_map(|item| item["content"].as_array())
            .flatten()
            .filter(|part| part["type"] == "output_text")
            .filter_map(|part| part["text"].as_str())
            .collect()
    }
}

impl OpenAIClient {
    pub async fn create_response(
        &self,
        request: ResponseRequest,
    ) -> Result<ModelResponse, OpenAIError> {
        Ok(serde_json::from_value(
            self.create_response_json(serde_json::to_value(request)?)
                .await?,
        )?)
    }

    pub async fn create_response_json(&self, body: Value) -> Result<Value, OpenAIError> {
        self.post_json(
            "/responses",
            crab_conductor_http::streaming_body(body, false)?,
        )
        .await
    }

    pub async fn create_response_stream(
        &self,
        request: ResponseRequest,
    ) -> Result<EventStream, OpenAIError> {
        self.create_response_stream_json(serde_json::to_value(request)?)
            .await
    }

    pub async fn create_response_stream_json(
        &self,
        body: Value,
    ) -> Result<EventStream, OpenAIError> {
        self.post_stream("/responses", body).await
    }
}
