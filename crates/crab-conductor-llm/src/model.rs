use async_trait::async_trait;
use futures::stream::BoxStream;

use crate::message::{Message, MessageChunk, ToolCall, ToolResult};

#[async_trait]
pub trait ChatModel: Send + Sync {
    async fn complete(&self, messages: Vec<Message>) -> anyhow::Result<Message>;

    async fn complete_stream(
        &self,
        messages: Vec<Message>,
    ) -> anyhow::Result<BoxStream<'static, anyhow::Result<MessageChunk>>>;

    async fn invoke_tools(&self, calls: Vec<ToolCall>) -> anyhow::Result<Vec<ToolResult>> {
        let _ = calls;
        Ok(Vec::new())
    }
}
