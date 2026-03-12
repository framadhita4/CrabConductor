#![cfg(feature = "anthropic")]

use futures::stream::{self, BoxStream};

use crate::message::{Message, MessageChunk};
use crate::model::ChatModel;

pub struct AnthropicChatModel;

#[async_trait::async_trait]
impl ChatModel for AnthropicChatModel {
    async fn complete(&self, messages: Vec<Message>) -> anyhow::Result<Message> {
        let _ = messages;
        anyhow::bail!("AnthropicChatModel::complete is not implemented yet");
    }

    async fn complete_stream(
        &self,
        messages: Vec<Message>,
    ) -> anyhow::Result<BoxStream<'static, anyhow::Result<MessageChunk>>> {
        let _ = messages;
        Ok(Box::pin(stream::empty()))
    }
}
