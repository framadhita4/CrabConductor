#![cfg(feature = "openai")]

use std::sync::Arc;

use futures::stream::{self, BoxStream};
use serde::{Deserialize, Serialize};

use crate::message::{Message, MessageChunk};
use crate::model::ChatModel;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenAiConfig {
    pub api_key: String,
    pub model: String,
    pub base_url: Option<String>,
}

pub struct OpenAiChatModel {
    pub config: Arc<OpenAiConfig>,
}

#[async_trait::async_trait]
impl ChatModel for OpenAiChatModel {
    async fn complete(&self, messages: Vec<Message>) -> anyhow::Result<Message> {
        let _ = messages;
        anyhow::bail!("OpenAiChatModel::complete is not implemented yet");
    }

    async fn complete_stream(
        &self,
        messages: Vec<Message>,
    ) -> anyhow::Result<BoxStream<'static, anyhow::Result<MessageChunk>>> {
        let _ = messages;
        Ok(Box::pin(stream::empty()))
    }
}
