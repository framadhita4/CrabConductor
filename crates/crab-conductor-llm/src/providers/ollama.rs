#![cfg(feature = "ollama")]

use futures::stream::{self, BoxStream};

use crate::message::{Message, MessageChunk};
use crate::model::ChatModel;

pub struct OllamaChatModel;

#[async_trait::async_trait]
impl ChatModel for OllamaChatModel {
    async fn complete(&self, messages: Vec<Message>) -> anyhow::Result<Message> {
        let _ = messages;
        anyhow::bail!("OllamaChatModel::complete is not implemented yet");
    }

    async fn complete_stream(
        &self,
        messages: Vec<Message>,
    ) -> anyhow::Result<BoxStream<'static, anyhow::Result<MessageChunk>>> {
        let _ = messages;
        Ok(Box::pin(stream::empty()))
    }
}
